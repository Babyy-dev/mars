#include "keptclipboard.h"

#include <QByteArray>
#include <QSet>
#include <QStringList>
#include <atomic>
#include <condition_variable>
#include <cerrno>
#include <csignal>
#include <chrono>
#include <cstring>
#include <mutex>
#include <optional>
#include <poll.h>
#include <pthread.h>
#include <sys/eventfd.h>
#include <thread>
#include <unistd.h>
#include <vector>
#include <wayland-client.h>

#include "fileoffer.h"
#include "pipewriter.h"
#include "qwayland-ext-data-control-v1.h"

class DataControlManager : public QtWayland::ext_data_control_manager_v1
{
public:
    DataControlManager(wl_registry *registry, uint32_t name)
        : QtWayland::ext_data_control_manager_v1(registry, name, 1)
    {
    }
    ~DataControlManager() override { destroy(); }
};

class CopyGlobals
{
public:
    explicit CopyGlobals(wl_display *display) : m_registry(wl_display_get_registry(display))
    {
        wl_registry_add_listener(m_registry, &kListener, this);
        wl_display_roundtrip(display);
    }
    ~CopyGlobals()
    {
        m_manager.reset();
        if (m_seat)
            wl_seat_destroy(m_seat);
        wl_registry_destroy(m_registry);
    }

    CopyGlobals(const CopyGlobals &) = delete;
    CopyGlobals &operator=(const CopyGlobals &) = delete;

    QtWayland::ext_data_control_manager_v1 *manager() const { return m_manager.get(); }
    wl_seat *seat() const { return m_seat; }

private:
    static void global(void *self, wl_registry *registry, uint32_t name, const char *interface,
                       uint32_t)
    {
        static_cast<CopyGlobals *>(self)->found(registry, name, interface);
    }
    static void globalRemoved(void *, wl_registry *, uint32_t) {}

    void found(wl_registry *registry, uint32_t name, const char *interface)
    {
        if (std::strcmp(interface, ext_data_control_manager_v1_interface.name) == 0)
            m_manager = std::make_unique<DataControlManager>(registry, name);
        else if (std::strcmp(interface, wl_seat_interface.name) == 0 && !m_seat)
            m_seat = static_cast<wl_seat *>(wl_registry_bind(registry, name, &wl_seat_interface, 1));
    }

    static const wl_registry_listener kListener;

    wl_registry *const m_registry;
    std::unique_ptr<DataControlManager> m_manager;
    wl_seat *m_seat = nullptr;
};

const wl_registry_listener CopyGlobals::kListener{&CopyGlobals::global,
                                                  &CopyGlobals::globalRemoved};

class KeptOffer : public QtWayland::ext_data_control_offer_v1
{
public:
    explicit KeptOffer(struct ::ext_data_control_offer_v1 *offer)
        : QtWayland::ext_data_control_offer_v1(offer)
    {
    }
    ~KeptOffer() override { destroy(); }

    const QSet<QString> &types() const { return m_types; }

protected:
    void ext_data_control_offer_v1_offer(const QString &type) override { m_types.insert(type); }

private:
    QSet<QString> m_types;
};

class KeptDevice : public QtWayland::ext_data_control_device_v1
{
public:
    KeptDevice(struct ::ext_data_control_device_v1 *device, std::function<void()> onFinished)
        : QtWayland::ext_data_control_device_v1(device), m_onFinished(std::move(onFinished))
    {
    }
    ~KeptDevice() override { destroy(); }

    const QSet<QString> &selectionTypes() const { return m_selectionTypes; }

protected:
    void ext_data_control_device_v1_data_offer(struct ::ext_data_control_offer_v1 *offer) override
    {
        m_offers.push_back(std::make_unique<KeptOffer>(offer));
    }
    void ext_data_control_device_v1_selection(struct ::ext_data_control_offer_v1 *offer) override
    {
        m_selectionTypes = typesOf(offer);
        m_offers.clear();
    }
    void ext_data_control_device_v1_primary_selection(struct ::ext_data_control_offer_v1 *) override
    {
        m_offers.clear();
    }
    void ext_data_control_device_v1_finished() override { m_onFinished(); }

private:
    QSet<QString> typesOf(const struct ::ext_data_control_offer_v1 *offer) const
    {
        for (const auto &announced : m_offers)
            if (announced->object() == offer)
                return announced->types();
        return {};
    }

    std::vector<std::unique_ptr<KeptOffer>> m_offers;
    QSet<QString> m_selectionTypes;
    std::function<void()> m_onFinished;
};

class KeptSource : public QtWayland::ext_data_control_source_v1
{
public:
    KeptSource(struct ::ext_data_control_source_v1 *source,
               std::function<void(const QString &, int)> onSend, std::function<void()> onCancelled)
        : QtWayland::ext_data_control_source_v1(source)
        , m_onSend(std::move(onSend))
        , m_onCancelled(std::move(onCancelled))
    {
    }
    ~KeptSource() override { destroy(); }

protected:
    void ext_data_control_source_v1_send(const QString &type, int32_t fd) override
    {
        m_onSend(type, fd);
    }
    void ext_data_control_source_v1_cancelled() override { m_onCancelled(); }

private:
    std::function<void(const QString &, int)> m_onSend;
    std::function<void()> m_onCancelled;
};

class QtWork
{
public:
    explicit QtWork(bool stopped) : m_allowed(!stopped && gate().enter()) {}
    ~QtWork()
    {
        if (m_allowed)
            gate().leave();
    }

    QtWork(const QtWork &) = delete;
    QtWork &operator=(const QtWork &) = delete;

    bool allowed() const { return m_allowed; }

    static void endBeforeQuit(std::chrono::milliseconds longest) { gate().close(longest); }

private:
    class Gate
    {
    public:
        bool enter()
        {
            const std::lock_guard held(m_lock);
            if (m_closed)
                return false;
            ++m_inside;
            return true;
        }

        void leave()
        {
            {
                const std::lock_guard held(m_lock);
                --m_inside;
            }
            m_left.notify_all();
        }

        void close(std::chrono::milliseconds longest)
        {
            std::unique_lock held(m_lock);
            m_closed = true;
            m_left.wait_for(held, longest, [this] { return m_inside == 0; });
        }

    private:
        std::mutex m_lock;
        std::condition_variable m_left;
        int m_inside = 0;
        bool m_closed = false;
    };

    static Gate &gate()
    {
        static Gate *const gate = new Gate;
        return *gate;
    }

    const bool m_allowed;
};

class CopyLink
{
public:
    explicit CopyLink(std::function<void()> onEnded)
        : m_stop(::eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK)), m_onEnded(std::move(onEnded))
    {
    }
    ~CopyLink() { ::close(m_stop); }

    CopyLink(const CopyLink &) = delete;
    CopyLink &operator=(const CopyLink &) = delete;

    int stopFd() const { return m_stop; }

    bool stopAsked() const
    {
        pollfd stop{m_stop, POLLIN, 0};
        return ::poll(&stop, 1, 0) > 0;
    }

    void stop()
    {
        {
            const std::lock_guard held(m_lock);
            m_onEnded = nullptr;
        }
        ::eventfd_write(m_stop, 1);
    }

    void tellEnded()
    {
        const std::lock_guard held(m_lock);
        if (m_onEnded)
            m_onEnded();
    }

    bool admitPaste()
    {
        if (m_pastes.fetch_add(1) < kMostPastes)
            return true;
        m_pastes.fetch_sub(1);
        return false;
    }

    void pasteEnded() { m_pastes.fetch_sub(1); }

    QByteArray pngInTurn(const QString &path, std::chrono::steady_clock::time_point deadline)
    {
        const std::unique_lock turn(m_decoding, deadline);
        if (!turn.owns_lock())
            return {};
        const QtWork work(stopAsked());
        return work.allowed() ? fileoffer::pngOf(path) : QByteArray();
    }

    bool isOriginalType(const QString &path, const QString &type) const
    {
        const QtWork work(stopAsked());
        return work.allowed() && fileoffer::isOriginalType(path, type);
    }

private:
    static constexpr int kMostPastes = 4;

    const int m_stop;
    std::mutex m_lock;
    std::function<void()> m_onEnded;
    std::atomic<int> m_pastes = 0;
    std::timed_mutex m_decoding;
};

namespace {

constexpr std::chrono::seconds kPasteLimit{10};
constexpr std::chrono::seconds kLongestQtWorkAtQuit{1};

void blockBrokenPipe()
{
    sigset_t brokenPipe;
    sigemptyset(&brokenPipe);
    sigaddset(&brokenPipe, SIGPIPE);
    pthread_sigmask(SIG_BLOCK, &brokenPipe, nullptr);
}

QString markTypeOf(const KeptFiles &files)
{
    return fileoffer::markType(files.mark);
}

std::optional<QStringList> offeredTypes(const KeptFiles &files, const CopyLink &link)
{
    const QtWork work(link.stopAsked());
    if (!work.allowed())
        return std::nullopt;
    return fileoffer::imageTypes(files.imagePath) + files.types.keys() +
           QStringList{markTypeOf(files)};
}

bool takesOver(const QSet<QString> &current, const QString &markType)
{
    return current.isEmpty() || current.contains(markType);
}

void writeOnItsOwn(int fd, std::shared_ptr<CopyLink> link,
                   std::function<void(PipeWriter &)> write)
{
    if (!link->admitPaste()) {
        ::close(fd);
        return;
    }
    const auto deadline = std::chrono::steady_clock::now() + kPasteLimit;
    std::thread([fd, link = std::move(link), write = std::move(write), deadline] {
        blockBrokenPipe();
        {
            PipeWriter pipe(fd, link->stopFd(), deadline);
            write(pipe);
        }
        link->pasteEnded();
    }).detach();
}

class CopyServer
{
public:
    CopyServer(KeptFiles files, std::shared_ptr<CopyLink> link)
        : m_files(std::move(files)), m_link(std::move(link))
    {
    }

    CopyServer(const CopyServer &) = delete;
    CopyServer &operator=(const CopyServer &) = delete;

    void serve(const QStringList &offered)
    {
        if (!m_connection) {
            qWarning("no Wayland connection: copied files leave the clipboard with the explorer");
            return;
        }
        m_globals = std::make_unique<CopyGlobals>(display());
        if (!m_globals->manager() || !m_globals->seat())
            qWarning("no ext-data-control or seat: copied files leave the clipboard with the "
                     "explorer");
        else if (takeSelection(offered))
            dispatchUntilEnded();
    }

private:
    wl_display *display() const { return m_connection.get(); }

    bool takeSelection(const QStringList &offered)
    {
        KeptDevice device(m_globals->manager()->get_data_device(m_globals->seat()),
                          [this] { m_ended = true; });
        wl_display_roundtrip(display());
        if (!takesOver(device.selectionTypes(), markTypeOf(m_files))) {
            qInfo("another copy took the clipboard first: the explorer's copy is not kept");
            return false;
        }
        if (m_ended || m_link->stopAsked())
            return false;
        m_source = std::make_unique<KeptSource>(
            m_globals->manager()->create_data_source(),
            [this](const QString &type, int fd) { send(type, fd); }, [this] { m_ended = true; });
        for (const QString &type : offered)
            m_source->offer(type);
        device.set_selection(m_source->object());
        wl_display_roundtrip(display());
        return true;
    }

    void dispatchUntilEnded()
    {
        pollfd waited[]{{wl_display_get_fd(display()), POLLIN, 0},
                        {m_link->stopFd(), POLLIN, 0}};
        while (!m_ended) {
            while (wl_display_prepare_read(display()) != 0)
                if (wl_display_dispatch_pending(display()) < 0)
                    return;
            if (m_ended) {
                wl_display_cancel_read(display());
                return;
            }
            wl_display_flush(display());
            const int ready = ::poll(waited, 2, -1);
            if (ready < 0 || waited[1].revents != 0) {
                wl_display_cancel_read(display());
                if (ready < 0 && errno == EINTR)
                    continue;
                return;
            }
            if (wl_display_read_events(display()) < 0 || wl_display_dispatch_pending(display()) < 0)
                return;
        }
    }

    void send(const QString &type, int fd) const
    {
        if (m_files.types.contains(type))
            writeBytes(fd, m_files.types.value(type).toString().toUtf8());
        else if (type == markTypeOf(m_files))
            writeBytes(fd, m_files.mark.toUtf8());
        else if (fileoffer::isPng(type))
            writeOnItsOwn(fd, m_link, [link = m_link, path = m_files.imagePath](PipeWriter &pipe) {
                pipe.write(link->pngInTurn(path, pipe.deadline()));
            });
        else
            writeOnItsOwn(fd, m_link,
                          [link = m_link, path = m_files.imagePath, type](PipeWriter &pipe) {
                              if (link->isOriginalType(path, type))
                                  fileoffer::streamFile(path, pipe);
                          });
    }

    void writeBytes(int fd, const QByteArray &bytes) const
    {
        writeOnItsOwn(fd, m_link, [bytes](PipeWriter &pipe) { pipe.write(bytes); });
    }

    const KeptFiles m_files;
    const std::shared_ptr<CopyLink> m_link;
    const std::unique_ptr<wl_display, decltype(&wl_display_disconnect)> m_connection{
        wl_display_connect(nullptr), &wl_display_disconnect};
    std::unique_ptr<CopyGlobals> m_globals;
    std::unique_ptr<KeptSource> m_source;
    bool m_ended = false;
};

void keepOnItsOwn(KeptFiles files, const std::shared_ptr<CopyLink> &link)
{
    const std::optional<QStringList> offered = offeredTypes(files, *link);
    if (offered && !link->stopAsked())
        CopyServer(std::move(files), link).serve(*offered);
    link->tellEnded();
}

}

KeptClipboard::KeptClipboard(KeptFiles files, std::function<void()> onEnded)
    : m_link(std::make_shared<CopyLink>(std::move(onEnded)))
{
    std::thread([files = std::move(files), link = m_link]() mutable {
        keepOnItsOwn(std::move(files), link);
    }).detach();
}

KeptClipboard::~KeptClipboard()
{
    m_link->stop();
}

void KeptClipboard::settleBeforeQuit()
{
    QtWork::endBeforeQuit(kLongestQtWorkAtQuit);
}
