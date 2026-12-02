#pragma once

#include <QJSValue>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class QJSEngine;
class QQmlEngine;
class QWindow;

void activateWindow(QWindow *window, const QString &givenToken = {});

class Launch : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    static Launch *create(QQmlEngine *, QJSEngine *);

    Q_INVOKABLE void call(const QString &verb, const QVariantMap &args,
                          const QJSValue &onReply = QJSValue());

private:
    explicit Launch(QJSEngine *engine);

    QPointer<QJSEngine> m_engine;
};
