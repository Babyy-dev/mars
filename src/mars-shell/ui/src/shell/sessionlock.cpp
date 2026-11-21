#include "sessionlock.h"

#include <QCoreApplication>
#include <QQmlEngine>
#include <QWindow>
#include <QtWaylandClient/private/qwaylandscreen_p.h>
#include <QtWaylandClient/private/qwaylandshellintegration_p.h>
#include <QtWaylandClient/private/qwaylandshellsurface_p.h>
#include <QtWaylandClient/private/qwaylandwindow_p.h>
#include <functional>

#include "qwayland-ext-session-lock-v1.h"
#include "shell.h"

class SessionLockGrant : public QtWayland::ext_session_lock_v1
{
public:
    SessionLockGrant(struct ::ext_session_lock_v1 *lock, std::function<void()> onLocked,
                     std::function<void()> onFinished)
        : QtWayland::ext_session_lock_v1(lock)
        , m_onLocked(std::move(onLocked))
        , m_onFinished(std::move(onFinished))
    {
    }
    ~SessionLockGrant() override
    {
        if (object())
            destroy();
    }

protected:
    void ext_session_lock_v1_locked() override { m_onLocked(); }
    void ext_session_lock_v1_finished() override { m_onFinished(); }

private:
    std::function<void()> m_onLocked;
    std::function<void()> m_onFinished;
};

namespace {

class LockShellSurface : public QtWaylandClient::QWaylandShellSurface,
                         public QtWayland::ext_session_lock_surface_v1
{
public:
    LockShellSurface(SessionLockGrant *grant, QtWaylandClient::QWaylandWindow *window)
        : QWaylandShellSurface(window)
        , QtWayland::ext_session_lock_surface_v1(
              grant->get_lock_surface(window->wlSurface(), window->waylandScreen()->output()))
    {
    }
    ~LockShellSurface() override { destroy(); }

    bool isExposed() const override { return m_configured; }
    bool commitSurfaceRole() const override { return false; }
    void applyConfigure() override { window()->resizeFromApplyConfigure(m_size); }

protected:
    void ext_session_lock_surface_v1_configure(uint32_t serial, uint32_t width,
                                               uint32_t height) override
    {
        ack_configure(serial);
        m_size = QSize(int(width), int(height));
        if (m_configured) {
            window()->applyConfigureWhenPossible();
            return;
        }
        m_configured = true;
        window()->resizeFromApplyConfigure(m_size);
        window()->updateExposure();
    }

private:
    bool m_configured = false;
    QSize m_size;
};

}

class SessionLockShell
    : public QtWaylandClient::QWaylandShellIntegrationTemplate<SessionLockShell>,
      public QtWayland::ext_session_lock_manager_v1
{
public:
    SessionLockShell() : QWaylandShellIntegrationTemplate(1) { initialize(nullptr); }
    ~SessionLockShell() override
    {
        if (object())
            destroy();
    }

    SessionLockGrant *grant = nullptr;

    QtWaylandClient::QWaylandShellSurface *
    createShellSurface(QtWaylandClient::QWaylandWindow *window) override
    {
        return new LockShellSurface(grant, window);
    }
};

SessionLock *SessionLock::instance()
{
    static SessionLock *lock = new SessionLock(QCoreApplication::instance());
    return lock;
}

SessionLock *SessionLock::create(QQmlEngine *, QJSEngine *)
{
    QQmlEngine::setObjectOwnership(instance(), QQmlEngine::CppOwnership);
    return instance();
}

SessionLock::SessionLock(QObject *parent)
    : QObject(parent)
    , m_shell(std::make_unique<SessionLockShell>())
{
}

SessionLock::~SessionLock() = default;

bool SessionLock::allowed() const
{
    return m_shell->isActive();
}

void SessionLock::lock()
{
    if (m_stage != Stage::Unlocked)
        return;
    if (!allowed()) {
        Shell::instance()->log(QStringLiteral("lock: not allowed here"));
        Q_EMIT refused();
        return;
    }
    m_grant = std::make_unique<SessionLockGrant>(
        m_shell->lock(), [this] { granted(); }, [this] { ended(); });
    m_shell->grant = m_grant.get();
    setStage(Stage::Locking);
}

void SessionLock::unlock()
{
    if (m_stage != Stage::Locked)
        return;
    m_grant->unlock_and_destroy();
    m_shell->grant = nullptr;
    m_grant.reset();
    setStage(Stage::Unlocked);
}

bool SessionLock::placeOnLock(QWindow *window)
{
    if (!m_grant)
        return false;
    auto *wayland = static_cast<QtWaylandClient::QWaylandWindow *>(window->handle());
    if (!wayland)
        return false;
    wayland->setShellIntegration(m_shell.get());
    return true;
}

void SessionLock::granted()
{
    setStage(Stage::Locked);
}

void SessionLock::ended()
{
    Shell::instance()->log(QStringLiteral("lock: the compositor refused or ended the lock"));
    m_shell->grant = nullptr;
    m_grant.reset();
    setStage(Stage::Unlocked);
    Q_EMIT refused();
}

void SessionLock::setStage(Stage stage)
{
    if (stage == m_stage)
        return;
    m_stage = stage;
    Q_EMIT stageChanged();
}
