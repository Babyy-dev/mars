#include "desktopapplication.h"

#include <QCoreApplication>
#include <QDBusAbstractAdaptor>
#include <QDBusConnection>
#include <QDBusError>
#include <QDBusMessage>
#include <QDBusVariant>
#include <QJSEngine>
#include <cstdio>

using namespace Qt::StringLiterals;

namespace {

constexpr QStringView kInterface = u"org.freedesktop.Application";
constexpr QStringView kActivationToken = u"activation-token";
constexpr QStringView kStartupId = u"desktop-startup-id";

QString objectPathOf(const QString &busName)
{
    QString path = u'/' + busName;
    return path.replace(u'.', u'/').replace(u'-', u'_');
}

QString activationTokenOf(const QVariantMap &platformData)
{
    return platformData.value(kActivationToken.toString()).toString();
}

QString textOf(const QVariant &value)
{
    if (value.metaType() == QMetaType::fromType<QDBusVariant>())
        return value.value<QDBusVariant>().variant().toString();
    return value.toString();
}

QVariantMap platformDataWith(const QString &activationToken)
{
    if (activationToken.isEmpty())
        return {};
    return {{kActivationToken.toString(), activationToken},
            {kStartupId.toString(), activationToken}};
}

class ApplicationAdaptor : public QDBusAbstractAdaptor
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.Application")
public:
    explicit ApplicationAdaptor(DesktopApplication *application)
        : QDBusAbstractAdaptor(application), m_application(application)
    {
    }

public Q_SLOTS:
    void Activate(const QVariantMap &platform_data) { m_application->activate(platform_data); }
    void ActivateAction(const QString &action_name, const QVariantList &parameter,
                        const QVariantMap &platform_data)
    {
        m_application->activateAction(action_name, parameter, platform_data);
    }

private:
    DesktopApplication *m_application;
};

}

DesktopApplication *DesktopApplication::instance()
{
    static DesktopApplication *application = new DesktopApplication;
    return application;
}

DesktopApplication *DesktopApplication::create(QQmlEngine *, QJSEngine *)
{
    DesktopApplication *application = instance();
    QJSEngine::setObjectOwnership(application, QJSEngine::CppOwnership);
    return application;
}

void DesktopApplication::serve(const QString &busName)
{
    new ApplicationAdaptor(this);
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (bus.registerObject(objectPathOf(busName), this) && bus.registerService(busName))
        return;
    std::fprintf(stderr, "mars-ui: can't serve %s on the session bus: %s\n", qPrintable(busName),
                 qPrintable(bus.lastError().message()));
}

void DesktopApplication::activate(const QVariantMap &platformData)
{
    Q_EMIT activated(activationTokenOf(platformData));
}

void DesktopApplication::activateAction(const QString &action, const QVariantList &parameter,
                                        const QVariantMap &platformData)
{
    Q_EMIT activated(activationTokenOf(platformData));
    Q_EMIT actionActivated(action, parameter.isEmpty() ? QString() : textOf(parameter.first()));
}

int raiseRunningInstance(int &argc, char **argv, const QString &busName)
{
    QCoreApplication app(argc, argv);
    QDBusMessage activate = QDBusMessage::createMethodCall(busName, objectPathOf(busName),
                                                           kInterface.toString(), u"Activate"_s);
    activate.setAutoStartService(false);
    activate << platformDataWith(qEnvironmentVariable("XDG_ACTIVATION_TOKEN"));
    const QDBusMessage reply = QDBusConnection::sessionBus().call(activate);
    if (reply.type() != QDBusMessage::ErrorMessage)
        return 0;
    std::fprintf(stderr, "mars-ui: couldn't raise the running %s: %s\n", qPrintable(busName),
                 qPrintable(reply.errorMessage()));
    return 1;
}

#include "desktopapplication.moc"
