#include "corehandle.h"

#include <QJSEngine>
#include <QUrl>

#include "replylog.h"

using namespace Qt::StringLiterals;

CoreClient::Reply scriptReply(QJSEngine *engine, const QJSValue &onReply)
{
    if (!onReply.isCallable())
        return {};
    return [guard = QPointer<QJSEngine>(engine), onReply](bool ok, const QVariant &data) mutable {
        if (guard)
            onReply.call(QJSValueList{QJSValue(ok), guard->toScriptValue(data)});
    };
}

CoreHandle *CoreHandle::create(QQmlEngine *, QJSEngine *engine)
{
    return new CoreHandle(engine);
}

CoreHandle::CoreHandle(QJSEngine *engine) : QObject(engine), m_engine(engine)
{
    CoreClient *client = CoreClient::instance();
    connect(client, &CoreClient::connectedChanged, this, &CoreHandle::connectedChanged);
    connect(client, &CoreClient::staleChanged, this, &CoreHandle::staleChanged);
    connect(client, &CoreClient::event, this, &CoreHandle::event);
}

void CoreHandle::call(const QString &verb, const QVariantMap &args, const QJSValue &onReply)
{
    CoreClient::instance()->call(verb, args, scriptReply(m_engine, onReply));
}

void CoreHandle::send(const QString &verb, const QVariantMap &args)
{
    CoreClient::instance()->send(verb, args);
}

QJSValue CoreHandle::logged(const QString &what)
{
    ReplyLog *&entry = m_replyLogs[what];
    if (!entry)
        entry = new ReplyLog(what, this);
    return m_engine->newQObject(entry).property(u"report"_s);
}

QString CoreHandle::segment(const QString &arg) const
{
    return QString::fromLatin1(QUrl::toPercentEncoding(arg));
}
