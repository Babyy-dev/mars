#pragma once

#include <QAbstractListModel>
#include <QHash>
#include <QJSValue>
#include <QLocalSocket>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QTimer>
#include <QVariant>
#include <QtQml/qqmlregistration.h>
#include <chrono>
#include <optional>

class QJSEngine;
class ReplyLog;
class QQmlEngine;

class RowModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("a Topic's rows")
    Q_PROPERTY(int count READ count NOTIFY countChanged)
public:
    enum Roles { RowRole = Qt::UserRole + 1, IdRole };
    explicit RowModel(QObject *parent = nullptr) : QAbstractListModel(parent) {}

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    int count() const { return int(m_rows.size()); }
    Q_INVOKABLE QVariantMap get(int i) const;
    Q_INVOKABLE int indexOf(const QString &id) const;
    Q_INVOKABLE QVariantList all() const;

    void reset(const QVariantList &rows);
    bool apply(const QVariantMap &op);

Q_SIGNALS:
    void countChanged();

private:
    bool insert(const QVariantMap &op);
    bool remove(const QVariantMap &op);
    bool update(const QVariantMap &op);
    bool move(const QVariantMap &op);
    void indexIds() const;

    QList<QVariantMap> m_rows;
    mutable QHash<QString, int> m_indexOfId;
};

class TopicData : public QObject
{
    Q_OBJECT
public:
    enum Kind { Unknown, State, List, Stream, Events };
    TopicData(const QString &name, QObject *parent);

    QString name;
    Kind kind = Unknown;
    bool ready = false;
    bool subscribed = false;
    qint64 seq = -1;
    bool partsDue = false;
    std::optional<QVariantList> heldRows;
    int refs = 0;
    QVariantMap state;
    QVariant value;
    RowModel *rows;

Q_SIGNALS:
    void changed();
    void event(const QString &name, const QVariant &data);
};

class CoreClient : public QObject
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
    static CoreClient *instance();
    static CoreClient *create(QQmlEngine *, QJSEngine *);

    void start(const QString &socketPath, const QString &role);

    bool connected() const { return m_welcomed; }
    bool stale() const { return m_stale; }
    QString session() const { return m_session; }
    QString profile() const { return m_profile; }
    QStringList catalog() const;
    bool knows(const QString &topic) const;

    Q_INVOKABLE void call(const QString &verb, const QVariantMap &args = {},
                          const QJSValue &onReply = QJSValue());
    Q_INVOKABLE void send(const QString &verb, const QVariantMap &args = {});
    Q_INVOKABLE QJSValue logged(const QString &what);
    Q_INVOKABLE QString segment(const QString &arg) const;
    void setShown(const QStringList &surfaces);

    TopicData *acquire(const QString &name);
    void release(TopicData *topic);

Q_SIGNALS:
    void connectedChanged();
    void staleChanged();
    void event(const QString &name, const QVariant &data);

private:
    explicit CoreClient(QObject *parent = nullptr);
    void connectNow();
    void onConnected();
    void onDisconnected();
    void onReadable();
    void receive(const QVariantMap &message);
    void welcomed(const QVariantMap &welcome);
    void applyTopicMessage(const QString &type, const QVariantMap &message);
    void applyPatch(TopicData *topic, const QString &type, const QVariantMap &message);
    void applySnapshot(TopicData *topic, const QVariantMap &message);
    void appendSnapshotRows(TopicData *topic, const QVariantMap &message);
    void deliverEvent(const QVariantMap &message);
    void deliverReply(const QString &type, const QVariantMap &message);
    void obeyBye(const QVariantMap &message);
    void write(const QVariantMap &message);
    void sendShown();
    void flushSubscriptions();
    void unsubscribePending();
    void subscribePending();
    void resync(TopicData *topic);
    void failPending(const QString &code, const QString &message);
    void reply(const QString &id, bool ok, const QVariant &data);
    TopicData::Kind catalogKind(const QString &topic) const;

    QLocalSocket m_socket;
    QString m_path, m_role;
    QTimer m_retry, m_staleTimer, m_subscribeTimer;
    std::chrono::milliseconds m_retryAfter;
    bool m_welcomed = false, m_stale = false;
    QString m_session, m_profile;
    QHash<QString, QString> m_kinds;
    QHash<QString, TopicData *> m_topics;
    QSet<QString> m_toSubscribe, m_toUnsubscribe;
    QHash<QString, QJSValue> m_pending;
    QHash<QString, QString> m_pendingVerb;
    QHash<QString, ReplyLog *> m_replyLogs;
    quint64 m_nextId = 1;
    QStringList m_shown;
    QJSEngine *m_engine = nullptr;
    bool m_shownSent = false;
};
