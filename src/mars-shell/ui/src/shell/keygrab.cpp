#include "keygrab.h"

#include <QGuiApplication>
#include <QPlatformSurfaceEvent>
#include <QQuickWindow>
#include <QtGui/qpa/qplatformwindow_p.h>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <memory>
#include <unordered_map>
#include <utility>
#include <wayland-client.h>

#include "qwayland-keyboard-shortcuts-inhibit-unstable-v1.h"

using QWaylandWindowIf = QNativeInterface::Private::QWaylandWindow;

namespace {

class InhibitManager : public QWaylandClientExtensionTemplate<InhibitManager>,
                       public QtWayland::zwp_keyboard_shortcuts_inhibit_manager_v1
{
public:
    InhibitManager() : QWaylandClientExtensionTemplate(1) { initialize(); }
    static InhibitManager *get()
    {
        static InhibitManager *manager = new InhibitManager;
        return manager;
    }
};

class WindowInhibitor : public QObject
{
public:
    explicit WindowInhibitor(QWindow *window) : m_window(window)
    {
        window->installEventFilter(this);
        followPlatformWindow();
        connect(InhibitManager::get(), &QWaylandClientExtension::activeChanged, this,
                &WindowInhibitor::followManager);
        inhibit();
    }
    ~WindowInhibitor() override { drop(); }

    int holders = 0;

protected:
    bool eventFilter(QObject *watched, QEvent *event) override
    {
        if (event->type() == QEvent::PlatformSurface) {
            const auto *surfaceEvent = static_cast<QPlatformSurfaceEvent *>(event);
            if (surfaceEvent->surfaceEventType() == QPlatformSurfaceEvent::SurfaceCreated) {
                followPlatformWindow();
                inhibit();
            } else {
                drop();
            }
        }
        return QObject::eventFilter(watched, event);
    }

private:
    void followPlatformWindow()
    {
        auto *wayland = m_window->nativeInterface<QWaylandWindowIf>();
        if (!wayland)
            return;
        connect(wayland, &QWaylandWindowIf::surfaceCreated, this, &WindowInhibitor::inhibit,
                Qt::UniqueConnection);
        connect(wayland, &QWaylandWindowIf::surfaceDestroyed, this, &WindowInhibitor::drop,
                Qt::UniqueConnection);
    }

    void followManager()
    {
        if (InhibitManager::get()->isActive())
            inhibit();
        else
            drop();
    }

    void inhibit()
    {
        InhibitManager *manager = InhibitManager::get();
        auto *app = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>();
        auto *wayland = m_window->nativeInterface<QWaylandWindowIf>();
        if (m_inhibitor || !manager->isActive() || !app || !app->seat() || !wayland
            || !wayland->surface())
            return;
        m_inhibitor = manager->inhibit_shortcuts(static_cast<wl_surface *>(wayland->surface()),
                                                 app->seat());
    }

    void drop()
    {
        if (m_inhibitor)
            zwp_keyboard_shortcuts_inhibitor_v1_destroy(std::exchange(m_inhibitor, nullptr));
    }

    QWindow *m_window;
    zwp_keyboard_shortcuts_inhibitor_v1 *m_inhibitor = nullptr;
};

std::unordered_map<QWindow *, std::unique_ptr<WindowInhibitor>> &inhibitors()
{
    static std::unordered_map<QWindow *, std::unique_ptr<WindowInhibitor>> byWindow;
    return byWindow;
}

void hold(QWindow *window)
{
    auto &slot = inhibitors()[window];
    if (!slot) {
        slot = std::make_unique<WindowInhibitor>(window);
        QObject::connect(window, &QObject::destroyed, slot.get(),
                         [window] { inhibitors().erase(window); });
    }
    ++slot->holders;
}

void release(QWindow *window)
{
    const auto found = inhibitors().find(window);
    if (found == inhibitors().end())
        return;
    if (--found->second->holders == 0)
        inhibitors().erase(found);
}

}

KeyGrab::KeyGrab(QQuickItem *parent) : QQuickItem(parent)
{
    connect(this, &QQuickItem::windowChanged, this, &KeyGrab::holdWhereWanted);
}

KeyGrab::~KeyGrab()
{
    if (m_heldWindow)
        release(m_heldWindow);
}

void KeyGrab::setActive(bool active)
{
    if (m_active == active)
        return;
    m_active = active;
    holdWhereWanted();
    Q_EMIT activeChanged();
}

void KeyGrab::holdWhereWanted()
{
    QQuickWindow *const wanted = m_active ? window() : nullptr;
    if (wanted == m_heldWindow)
        return;
    if (m_heldWindow)
        release(m_heldWindow);
    m_heldWindow = wanted;
    if (wanted)
        hold(wanted);
}
