#pragma once

#include <QHash>
#include <QJSValue>
#include <QObject>
#include <QPointer>
#include <QStringList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

#include "client.h"

class QJSEngine;
class QQmlEngine;
class ReplyLog;

CoreClient::Reply scriptReply(QJSEngine *engine, const QJSValue &onReply);

class CoreHandle : public QObject
{
    Q_OBJECT
    QML_NAMED_ELEMENT(Core)
    QML_SINGLETON
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(bool stale READ stale NOTIFY staleChanged)
    Q_PROPERTY(QString session READ session NOTIFY connectedChanged)
    Q_PROPERTY(QString profile READ profile NOTIFY connectedChanged)
    Q_PROPERTY(QStringList catalog READ catalog NOTIFY connectedChanged)
public:
    static CoreHandle *create(QQmlEngine *, QJSEngine *engine);

    bool connected() const { return CoreClient::instance()->connected(); }
    bool stale() const { return CoreClient::instance()->stale(); }
    QString session() const { return CoreClient::instance()->session(); }
    QString profile() const { return CoreClient::instance()->profile(); }
    QStringList catalog() const { return CoreClient::instance()->catalog(); }

    Q_INVOKABLE void call(const QString &verb, const QVariantMap &args = {},
                          const QJSValue &onReply = QJSValue());
    Q_INVOKABLE void send(const QString &verb, const QVariantMap &args = {});
    Q_INVOKABLE QJSValue logged(const QString &what);
    Q_INVOKABLE QString segment(const QString &arg) const;

Q_SIGNALS:
    void connectedChanged();
    void staleChanged();
    void event(const QString &name, const QVariant &data);

private:
    explicit CoreHandle(QJSEngine *engine);

    QPointer<QJSEngine> m_engine;
    QHash<QString, ReplyLog *> m_replyLogs;
};
