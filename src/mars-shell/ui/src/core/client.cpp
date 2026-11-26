#include "client.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QJSEngine>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlEngine>
#include <QUrl>
#include <cstdio>
#include <unistd.h>

#include "patch.h"
#include "replylog.h"

using namespace Qt::StringLiterals;
using std::chrono::milliseconds;

namespace {

constexpr int kProtocolVersion = 1;
constexpr qint64 kLongestLineBytes = 16 << 20;
constexpr milliseconds kStaleAfter{1000};
constexpr milliseconds kLongestReadTurn{8};
constexpr milliseconds kFirstRetry{50};
constexpr milliseconds kLongestRetry{1000};
constexpr int kExitOtherProtocol = 3;
constexpr QStringView kShellRole = u"ui";

void log(const QString &line)
{
    std::fprintf(stderr, "mars-ui: core: %s\n", qPrintable(line));
}

TopicData::Kind kindNamed(const QString &kind)
{
    if (kind == u"state")
        return TopicData::State;
    if (kind == u"list")
        return TopicData::List;
    if (kind == u"stream")
        return TopicData::Stream;
    if (kind == u"events")
        return TopicData::Events;
    return TopicData::Unknown;
}

QString familyOf(const QString &topic)
{
    const int slash = topic.indexOf(u'/');
    return slash > 0 ? topic.left(slash) + u"/*"_s : QString();
}

QString listIdOf(const QVariantMap &row)
{
    return row.value(u"list_id"_s, row.value(u"id"_s)).toString();
}

}

int RowModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant RowModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_rows.size())
        return {};
    const QVariantMap &row = m_rows.at(index.row());
    if (role == RowRole)
        return row;
    if (role == IdRole)
        return row.value(u"id"_s);
    return {};
}

QHash<int, QByteArray> RowModel::roleNames() const
{
    return {{RowRole, "row"}, {IdRole, "rowId"}};
}

QVariantMap RowModel::get(int i) const
{
    return i >= 0 && i < m_rows.size() ? m_rows.at(i) : QVariantMap();
}

int RowModel::indexOf(const QString &id) const
{
    if (m_indexOfId.isEmpty())
        indexIds();
    return m_indexOfId.value(id, -1);
}

void RowModel::indexIds() const
{
    m_indexOfId.reserve(m_rows.size());
    for (int i = int(m_rows.size()) - 1; i >= 0; --i)
        m_indexOfId.insert(m_rows.at(i).value(u"id"_s).toString(), i);
}

QVariantList RowModel::all() const
{
    QVariantList out;
    out.reserve(m_rows.size());
    for (const QVariantMap &row : m_rows)
        out.append(row);
    return out;
}

void RowModel::reset(const QVariantList &rows)
{
    const int before = int(m_rows.size());
    beginResetModel();
    m_indexOfId.clear();
    m_rows.clear();
    m_rows.reserve(rows.size());
    for (const QVariant &row : rows)
        m_rows.append(row.toMap());
    endResetModel();
    if (before != m_rows.size())
        Q_EMIT countChanged();
}

bool RowModel::apply(const QVariantMap &op)
{
    const QString kind = op.value(u"op"_s).toString();
    if (kind == u"insert")
        return insert(op);
    if (kind == u"remove")
        return remove(op);
    if (kind == u"update")
        return update(op);
    if (kind == u"move")
        return move(op);
    if (kind == u"reset") {
        reset(op.value(u"rows"_s).toList());
        return true;
    }
    return false;
}

bool RowModel::insert(const QVariantMap &op)
{
    const int at = op.value(u"at"_s).toInt();
    const QVariantList rows = op.value(u"rows"_s).toList();
    const bool atFits = at >= 0 && at <= m_rows.size();
    if (!atFits || rows.isEmpty())
        return atFits && rows.isEmpty();
    beginInsertRows({}, at, at + int(rows.size()) - 1);
    m_indexOfId.clear();
    for (int i = 0; i < rows.size(); ++i)
        m_rows.insert(at + i, rows.at(i).toMap());
    endInsertRows();
    Q_EMIT countChanged();
    return true;
}

bool RowModel::remove(const QVariantMap &op)
{
    const int at = op.value(u"at"_s).toInt();
    const int count = op.value(u"n"_s, 1).toInt();
    if (at < 0 || count < 1 || at + count > m_rows.size())
        return false;
    beginRemoveRows({}, at, at + count - 1);
    m_indexOfId.clear();
    m_rows.remove(at, count);
    endRemoveRows();
    Q_EMIT countChanged();
    return true;
}

bool RowModel::update(const QVariantMap &op)
{
    const int at = op.value(u"at"_s).toInt();
    if (at < 0 || at >= m_rows.size()
        || listIdOf(m_rows.at(at)) != op.value(u"id"_s).toString())
        return false;
    QVariant row = m_rows.at(at);
    patch::merge(row, op.value(u"set"_s));
    const QVariantMap merged = row.toMap();
    if (merged.value(u"id"_s) != m_rows.at(at).value(u"id"_s))
        m_indexOfId.clear();
    m_rows[at] = merged;
    const QModelIndex changed = index(at);
    Q_EMIT dataChanged(changed, changed);
    return true;
}

bool RowModel::move(const QVariantMap &op)
{
    const int from = op.value(u"from"_s).toInt();
    const int to = op.value(u"to"_s).toInt();
    const int count = int(m_rows.size());
    if (from < 0 || from >= count || to < 0 || to >= count)
        return false;
    if (from == to)
        return true;
    beginMoveRows({}, from, from, {}, to > from ? to + 1 : to);
    m_indexOfId.clear();
    m_rows.move(from, to);
    endMoveRows();
    return true;
}

TopicData::TopicData(const QString &n, QObject *parent)
    : QObject(parent)
    , name(n)
    , rows(new RowModel(this))
{
}

CoreClient *CoreClient::instance()
{
    static CoreClient *client = new CoreClient(QCoreApplication::instance());
    return client;
}

CoreClient *CoreClient::create(QQmlEngine *, QJSEngine *engine)
{
    instance()->m_engine = engine;
    QJSEngine::setObjectOwnership(instance(), QJSEngine::CppOwnership);
    return instance();
}

CoreClient::CoreClient(QObject *parent)
    : QObject(parent)
    , m_retryAfter(kFirstRetry)
{
    m_retry.setSingleShot(true);
    connect(&m_retry, &QTimer::timeout, this, &CoreClient::connectNow);
    m_staleTimer.setSingleShot(true);
    m_staleTimer.setInterval(kStaleAfter);
    connect(&m_staleTimer, &QTimer::timeout, this, [this] {
        if (!m_welcomed && !m_stale) {
            m_stale = true;
            Q_EMIT staleChanged();
        }
    });
    m_subscribeTimer.setSingleShot(true);
    m_subscribeTimer.setInterval(0);
    connect(&m_subscribeTimer, &QTimer::timeout, this, &CoreClient::flushSubscriptions);
    connect(&m_socket, &QLocalSocket::connected, this, &CoreClient::onConnected);
    connect(&m_socket, &QLocalSocket::stateChanged, this, [this](QLocalSocket::LocalSocketState s) {
        if (s == QLocalSocket::UnconnectedState)
            QMetaObject::invokeMethod(this, &CoreClient::onDisconnected, Qt::QueuedConnection);
    });
    connect(&m_socket, &QLocalSocket::readyRead, this, &CoreClient::onReadable);
    m_socket.setReadBufferSize(0);
}

void CoreClient::start(const QString &socketPath, const QString &role)
{
    m_path = socketPath;
    m_role = role;
    m_staleTimer.start();
    connectNow();
}

void CoreClient::connectNow()
{
    if (m_socket.state() != QLocalSocket::UnconnectedState)
        return;
    m_socket.connectToServer(m_path);
}

void CoreClient::onConnected()
{
    m_retryAfter = kFirstRetry;
    write({{u"t"_s, u"hello"_s},
           {u"proto"_s, kProtocolVersion},
           {u"role"_s, m_role},
           {u"build"_s, QStringLiteral(MARS_UI_BUILD)},
           {u"pid"_s, qint64(::getpid())}});
}

void CoreClient::onDisconnected()
{
    if (m_retry.isActive() || m_socket.state() != QLocalSocket::UnconnectedState)
        return;
    const bool wasWelcomed = m_welcomed;
    m_welcomed = false;
    m_shownSent = false;
    for (TopicData *topic : std::as_const(m_topics)) {
        topic->subscribed = false;
        topic->seq = -1;
    }
    m_toUnsubscribe.clear();
    failPending(u"disconnected"_s, u"the link to core dropped"_s);
    if (wasWelcomed) {
        log(u"disconnected; reconnecting"_s);
        Q_EMIT connectedChanged();
        m_staleTimer.start();
    }
    m_retry.start(m_retryAfter);
    m_retryAfter = std::min(m_retryAfter * 2, kLongestRetry);
}

void CoreClient::write(const QVariantMap &message)
{
    if (m_socket.state() != QLocalSocket::ConnectedState)
        return;
    QByteArray line =
        QJsonDocument(QJsonObject::fromVariantMap(message)).toJson(QJsonDocument::Compact);
    line += '\n';
    m_socket.write(line);
}

void CoreClient::onReadable()
{
    QElapsedTimer turn;
    turn.start();
    while (m_socket.canReadLine()) {
        if (turn.elapsed() > kLongestReadTurn.count()) {
            QTimer::singleShot(0, this, &CoreClient::onReadable);
            return;
        }
        const QByteArray line = m_socket.readLine(kLongestLineBytes);
        if (!line.endsWith('\n')) {
            log(u"a line over 16 MiB: closing"_s);
            m_socket.abort();
            return;
        }
        QJsonParseError error;
        const QJsonDocument document = QJsonDocument::fromJson(line, &error);
        if (!document.isObject()) {
            log(u"not a message: "_s + error.errorString());
            continue;
        }
        receive(document.object().toVariantMap());
        if (m_socket.state() != QLocalSocket::ConnectedState)
            return;
    }
    if (m_socket.bytesAvailable() > kLongestLineBytes) {
        log(u"a line over 16 MiB: closing"_s);
        m_socket.abort();
    }
}

void CoreClient::receive(const QVariantMap &message)
{
    const QString type = message.value(u"t"_s).toString();
    if (type == u"welcome")
        welcomed(message);
    else if (type == u"snap" || type == u"rows" || type == u"set" || type == u"list"
             || type == u"val")
        applyTopicMessage(type, message);
    else if (type == u"ev")
        deliverEvent(message);
    else if (type == u"ok" || type == u"err")
        deliverReply(type, message);
    else if (type == u"bye")
        obeyBye(message);
}

void CoreClient::welcomed(const QVariantMap &welcome)
{
    if (welcome.value(u"proto"_s).toInt() != kProtocolVersion) {
        log(u"core speaks another protocol version; exiting (3)"_s);
        QCoreApplication::exit(kExitOtherProtocol);
        return;
    }
    const QString coreBuild = welcome.value(u"build"_s).toString();
    if (coreBuild != QStringLiteral(MARS_UI_BUILD))
        log(u"core build %1, ui build %2 (same protocol: fine)"_s.arg(
            coreBuild, QStringLiteral(MARS_UI_BUILD)));
    m_kinds.clear();
    for (const QVariant &entry : welcome.value(u"topics"_s).toList()) {
        const QVariantMap topic = entry.toMap();
        m_kinds.insert(topic.value(u"name"_s).toString(), topic.value(u"kind"_s).toString());
    }
    const QString session = welcome.value(u"session"_s).toString();
    if (!m_session.isEmpty() && session != m_session)
        log(u"core restarted (new session)"_s);
    m_session = session;
    m_profile = welcome.value(u"profile"_s).toString();
    m_welcomed = true;
    m_staleTimer.stop();
    for (TopicData *topic : std::as_const(m_topics))
        if (topic->refs > 0)
            m_toSubscribe.insert(topic->name);
    flushSubscriptions();
    sendShown();
    log(u"connected to %1 (%2 profile)"_s.arg(m_path, m_profile));
    if (m_stale) {
        m_stale = false;
        Q_EMIT staleChanged();
    }
    Q_EMIT connectedChanged();
}

void CoreClient::applyTopicMessage(const QString &type, const QVariantMap &message)
{
    TopicData *topic = m_topics.value(message.value(u"topic"_s).toString());
    if (!topic || !topic->subscribed)
        return;
    if (type == u"snap") {
        applySnapshot(topic, message);
        return;
    }
    if (type == u"rows") {
        appendSnapshotRows(topic, message);
        return;
    }
    if (type == u"val") {
        topic->kind = TopicData::Stream;
        topic->value = message.value(u"data"_s);
        topic->ready = true;
        Q_EMIT topic->changed();
        return;
    }
    const qint64 seq = message.value(u"seq"_s).toLongLong();
    if (topic->seq < 0 || topic->partsDue || seq != topic->seq + 1) {
        resync(topic);
        return;
    }
    topic->seq = seq;
    applyPatch(topic, type, message);
}

void CoreClient::applyPatch(TopicData *topic, const QString &type, const QVariantMap &message)
{
    if (type == u"set") {
        QVariant whole = topic->state;
        patch::merge(whole, message.value(u"data"_s));
        topic->state = whole.toMap();
        Q_EMIT topic->changed();
        return;
    }
    for (const QVariant &op : message.value(u"ops"_s).toList()) {
        if (!topic->rows->apply(op.toMap())) {
            resync(topic);
            return;
        }
    }
}

void CoreClient::applySnapshot(TopicData *topic, const QVariantMap &message)
{
    if (message.contains(u"seq"_s))
        topic->seq = message.value(u"seq"_s).toLongLong();
    const QVariant data = message.value(u"data"_s);
    const bool more = message.value(u"more"_s).toBool();
    topic->partsDue = more;
    topic->heldRows.reset();
    if (topic->kind == TopicData::Unknown)
        topic->kind =
            data.typeId() == QMetaType::QVariantList ? TopicData::List : TopicData::State;
    if (more && topic->ready && topic->kind == TopicData::List) {
        topic->heldRows = data.toList();
        return;
    }
    switch (topic->kind) {
    case TopicData::List:
        topic->rows->reset(data.toList());
        break;
    case TopicData::Stream:
        topic->value = data;
        break;
    default:
        topic->state = data.toMap();
        break;
    }
    topic->ready = message.value(u"ready"_s, true).toBool() && !more;
    Q_EMIT topic->changed();
}

void CoreClient::appendSnapshotRows(TopicData *topic, const QVariantMap &message)
{
    if (topic->seq < 0)
        return;
    if (!topic->partsDue || topic->kind != TopicData::List
        || message.value(u"seq"_s).toLongLong() != topic->seq) {
        resync(topic);
        return;
    }
    const bool last = !message.value(u"more"_s).toBool();
    if (topic->heldRows) {
        topic->heldRows->append(message.value(u"data"_s).toList());
        if (!last)
            return;
        topic->rows->reset(*topic->heldRows);
        topic->heldRows.reset();
    } else {
        const QVariantMap append{{u"op"_s, u"insert"_s},
                                 {u"at"_s, topic->rows->rowCount()},
                                 {u"rows"_s, message.value(u"data"_s)}};
        if (!topic->rows->apply(append)) {
            resync(topic);
            return;
        }
    }
    if (last) {
        topic->partsDue = false;
        topic->ready = true;
        Q_EMIT topic->changed();
    }
}

void CoreClient::deliverEvent(const QVariantMap &message)
{
    const QString name = message.value(u"ev"_s).toString();
    const QVariant data = message.value(u"data"_s);
    if (TopicData *channel = m_topics.value(message.value(u"channel"_s).toString()))
        Q_EMIT channel->event(name, data);
    Q_EMIT event(name, data);
}

void CoreClient::deliverReply(const QString &type, const QVariantMap &message)
{
    const QString id = message.value(u"id"_s).toString();
    if (type == u"ok") {
        reply(id, true, message.value(u"data"_s));
        return;
    }
    const QVariantMap error{{u"code"_s, message.value(u"code"_s)},
                            {u"msg"_s, message.value(u"msg"_s)},
                            {u"detail"_s, message.value(u"detail"_s)}};
    if (id.isEmpty() || !m_pending.contains(id))
        log(u"err %1: %2"_s.arg(message.value(u"code"_s).toString(),
                                message.value(u"msg"_s).toString()));
    if (!id.isEmpty())
        reply(id, false, error);
}

void CoreClient::obeyBye(const QVariantMap &message)
{
    const QString why = message.value(u"why"_s).toString();
    log(u"core said bye: "_s + why);
    if (why == u"proto")
        QCoreApplication::exit(kExitOtherProtocol);
    else if (why == u"replaced")
        QCoreApplication::exit(0);
}

void CoreClient::resync(TopicData *topic)
{
    log(u"resync "_s + topic->name);
    topic->seq = -1;
    topic->partsDue = false;
    topic->heldRows.reset();
    write({{u"t"_s, u"resync"_s}, {u"topic"_s, topic->name}});
}

QStringList CoreClient::catalog() const
{
    return m_kinds.keys();
}

bool CoreClient::knows(const QString &topic) const
{
    if (m_kinds.contains(topic))
        return true;
    const QString family = familyOf(topic);
    return !family.isEmpty() && m_kinds.contains(family);
}

TopicData::Kind CoreClient::catalogKind(const QString &topic) const
{
    const QString family = familyOf(topic);
    return kindNamed(m_kinds.value(family.isEmpty() ? topic : family));
}

TopicData *CoreClient::acquire(const QString &name)
{
    TopicData *topic = m_topics.value(name);
    if (!topic) {
        topic = new TopicData(name, this);
        topic->kind = catalogKind(name);
        m_topics.insert(name, topic);
    }
    if (topic->refs++ == 0) {
        m_toUnsubscribe.remove(name);
        if (!topic->subscribed)
            m_toSubscribe.insert(name);
        m_subscribeTimer.start();
    }
    return topic;
}

void CoreClient::release(TopicData *topic)
{
    if (!topic || --topic->refs > 0)
        return;
    m_toSubscribe.remove(topic->name);
    if (topic->subscribed)
        m_toUnsubscribe.insert(topic->name);
    m_subscribeTimer.start();
}

void CoreClient::flushSubscriptions()
{
    if (!m_welcomed)
        return;
    unsubscribePending();
    subscribePending();
}

void CoreClient::unsubscribePending()
{
    if (m_toUnsubscribe.isEmpty())
        return;
    const QStringList names(m_toUnsubscribe.begin(), m_toUnsubscribe.end());
    write({{u"t"_s, u"unsub"_s}, {u"topics"_s, names}});
    for (const QString &name : names) {
        TopicData *topic = m_topics.take(name);
        if (!topic)
            continue;
        if (topic->refs > 0)
            m_topics.insert(name, topic);
        else
            topic->deleteLater();
    }
    m_toUnsubscribe.clear();
}

void CoreClient::subscribePending()
{
    if (m_toSubscribe.isEmpty())
        return;
    QStringList names;
    for (const QString &name : std::as_const(m_toSubscribe)) {
        TopicData *topic = m_topics.value(name);
        if (!topic || topic->refs <= 0)
            continue;
        if (!knows(name))
            log(u"core has no topic "_s + name + u" (yet)"_s);
        topic->subscribed = true;
        topic->seq = -1;
        if (const TopicData::Kind kind = catalogKind(name); kind != TopicData::Unknown)
            topic->kind = kind;
        names.append(name);
    }
    m_toSubscribe.clear();
    if (names.isEmpty())
        return;
    const QString id = u"s"_s + QString::number(m_nextId++);
    write({{u"t"_s, u"sub"_s}, {u"id"_s, id}, {u"topics"_s, names}});
}

void CoreClient::call(const QString &verb, const QVariantMap &args, const QJSValue &onReply)
{
    if (!m_welcomed) {
        if (onReply.isCallable()) {
            QJSValue callback = onReply;
            const QVariantMap error{{u"code"_s, u"disconnected"_s},
                                    {u"msg"_s, u"core is not connected"_s}};
            QMetaObject::invokeMethod(
                this,
                [this, callback, error]() mutable {
                    if (m_engine)
                        callback.call(
                            QJSValueList{QJSValue(false), m_engine->toScriptValue(error)});
                },
                Qt::QueuedConnection);
        }
        log(u"%1: not connected"_s.arg(verb));
        return;
    }
    const QString id = u"c"_s + QString::number(m_nextId++);
    m_pending.insert(id, onReply);
    m_pendingVerb.insert(id, verb);
    write({{u"t"_s, u"cmd"_s}, {u"id"_s, id}, {u"do"_s, verb}, {u"args"_s, args}});
}

void CoreClient::send(const QString &verb, const QVariantMap &args)
{
    if (!m_welcomed)
        return;
    write({{u"t"_s, u"cmd"_s}, {u"do"_s, verb}, {u"args"_s, args}});
}

QString CoreClient::segment(const QString &arg) const
{
    return QString::fromLatin1(QUrl::toPercentEncoding(arg));
}

QJSValue CoreClient::logged(const QString &what)
{
    ReplyLog *&entry = m_replyLogs[what];
    if (!entry)
        entry = new ReplyLog(what, this);
    return m_engine->newQObject(entry).property(u"report"_s);
}

void CoreClient::reply(const QString &id, bool ok, const QVariant &data)
{
    if (id.startsWith(u's'))
        return;
    QJSValue callback = m_pending.take(id);
    const QString verb = m_pendingVerb.take(id);
    if (!ok) {
        const QVariantMap error = data.toMap();
        log(u"%1: %2 (%3)"_s.arg(verb, error.value(u"code"_s).toString(),
                                 error.value(u"msg"_s).toString()));
    }
    if (callback.isCallable() && m_engine)
        callback.call(QJSValueList{QJSValue(ok), m_engine->toScriptValue(data)});
}

void CoreClient::failPending(const QString &code, const QString &message)
{
    const auto pending = std::exchange(m_pending, {});
    m_pendingVerb.clear();
    const QVariantMap error{{u"code"_s, code}, {u"msg"_s, message}};
    for (QJSValue callback : pending)
        if (callback.isCallable() && m_engine)
            callback.call(QJSValueList{QJSValue(false), m_engine->toScriptValue(error)});
}

void CoreClient::sendShown()
{
    if (m_role != kShellRole)
        return;
    write({{u"t"_s, u"cmd"_s},
           {u"do"_s, u"ui.shown"_s},
           {u"args"_s, QVariantMap{{u"surfaces"_s, m_shown}}}});
    m_shownSent = true;
}

void CoreClient::setShown(const QStringList &surfaces)
{
    QStringList sorted = surfaces;
    sorted.sort();
    sorted.removeDuplicates();
    if (sorted == m_shown && m_shownSent)
        return;
    m_shown = sorted;
    if (m_welcomed)
        sendShown();
}
