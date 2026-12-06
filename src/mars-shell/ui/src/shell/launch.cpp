#include "launch.h"

#include <QGuiApplication>
#include <QJSEngine>
#include <QPointer>
#include <QTimer>
#include <QWindow>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <QtWaylandClient/private/qwaylanddisplay_p.h>
#include <QtWaylandClient/private/qwaylandintegration_p.h>
#include <QtWaylandClient/private/qwaylandwindow_p.h>
#include <chrono>
#include <functional>

#include "corehandle.h"
#include "qwayland-xdg-activation-v1.h"
#include "shell.h"

using namespace Qt::StringLiterals;

namespace {

constexpr std::chrono::milliseconds kTokenWait{100};

class Activation : public QWaylandClientExtensionTemplate<Activation>,
                   public QtWayland::xdg_activation_v1
{
public:
    Activation() : QWaylandClientExtensionTemplate(1) { initialize(); }
    static Activation *get()
    {
        static Activation *activation = new Activation;
        return activation;
    }
};

class TokenRequest : public QObject, public QtWayland::xdg_activation_token_v1
{
public:
    TokenRequest(::xdg_activation_token_v1 *token, std::function<void(const QString &)> use)
        : QtWayland::xdg_activation_token_v1(token), m_use(std::move(use))
    {
        QTimer::singleShot(kTokenWait, this, [this] { finish({}); });
    }
    ~TokenRequest() override { destroy(); }

protected:
    void xdg_activation_token_v1_done(const QString &token) override { finish(token); }

private:
    void finish(const QString &token)
    {
        if (!m_use)
            return;
        std::exchange(m_use, nullptr)(token);
        deleteLater();
    }

    std::function<void(const QString &)> m_use;
};

::wl_surface *lastInputSurface()
{
    auto *integration = QtWaylandClient::QWaylandIntegration::instance();
    QtWaylandClient::QWaylandWindow *window =
        integration ? integration->display()->lastInputWindow() : nullptr;
    return window ? window->wlSurface() : nullptr;
}

void withActivationToken(const std::function<void(const QString &)> &use)
{
    auto *wayland = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>();
    if (!wayland || !Activation::get()->isActive()) {
        use({});
        return;
    }
    auto *request =
        new TokenRequest(Activation::get()->get_activation_token(), [use](const QString &token) {
            Shell::instance()->afterLeavingLayersReleaseKeyboard([use, token] { use(token); });
        });
    request->set_serial(wayland->lastInputSerial(), wayland->lastInputSeat());
    if (::wl_surface *surface = lastInputSurface())
        request->set_surface(surface);
    request->commit();
}

void activateWithToken(QWindow *window, const QString &token)
{
    if (!window || token.isEmpty() || !Activation::get()->isActive())
        return;
    auto *platform = static_cast<QtWaylandClient::QWaylandWindow *>(window->handle());
    if (::wl_surface *surface = platform ? platform->wlSurface() : nullptr)
        Activation::get()->activate(token, surface);
}

}

void activateWindow(QWindow *window, const QString &givenToken)
{
    if (!window || !window->handle())
        return;
    if (!givenToken.isEmpty()) {
        activateWithToken(window, givenToken);
        return;
    }
    QPointer<QWindow> guard(window);
    withActivationToken([guard](const QString &token) { activateWithToken(guard, token); });
}

Launch *Launch::create(QQmlEngine *, QJSEngine *engine)
{
    return new Launch(engine);
}

Launch::Launch(QJSEngine *engine) : QObject(engine), m_engine(engine) {}

void Launch::call(const QString &verb, const QVariantMap &args, const QJSValue &onReply)
{
    withActivationToken([verb, args, reply = scriptReply(m_engine, onReply)](const QString &token) {
        QVariantMap withToken = args;
        if (!token.isEmpty())
            withToken.insert(u"token"_s, token);
        CoreClient::instance()->call(verb, withToken, reply);
    });
}
