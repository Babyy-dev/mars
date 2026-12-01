#pragma once

#include <QObject>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class QJSEngine;
class QQmlEngine;

class DesktopApplication : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    static DesktopApplication *instance();
    static DesktopApplication *create(QQmlEngine *, QJSEngine *);

    void serve(const QString &busName);

    void activate(const QVariantMap &platformData);
    void activateAction(const QString &action, const QVariantList &parameter,
                        const QVariantMap &platformData);

Q_SIGNALS:
    void activated(const QString &activationToken);
    void actionActivated(const QString &action, const QString &parameter);

private:
    explicit DesktopApplication(QObject *parent = nullptr) : QObject(parent) {}
};

int raiseRunningInstance(int &argc, char **argv, const QString &busName);
