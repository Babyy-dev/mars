#pragma once

#include <QObject>
#include <QtQml/qqmlregistration.h>
#include <memory>

class QJSEngine;
class QQmlEngine;
class QWindow;
class SessionLockGrant;
class SessionLockShell;

class SessionLock : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(Stage stage READ stage NOTIFY stageChanged)
    Q_PROPERTY(bool held READ held NOTIFY stageChanged)
    Q_PROPERTY(bool allowed READ allowed NOTIFY stageChanged)
public:
    enum class Stage { Unlocked, Locking, Locked };
    Q_ENUM(Stage)

    static SessionLock *instance();
    static SessionLock *create(QQmlEngine *, QJSEngine *);
    ~SessionLock() override;

    Stage stage() const { return m_stage; }
    bool held() const { return m_stage != Stage::Unlocked; }
    bool allowed() const;

    Q_INVOKABLE void lock();
    Q_INVOKABLE void unlock();
    bool placeOnLock(QWindow *window);

Q_SIGNALS:
    void stageChanged();
    void refused();

private:
    explicit SessionLock(QObject *parent = nullptr);
    void setStage(Stage stage);
    void granted();
    void ended();

    std::unique_ptr<SessionLockShell> m_shell;
    std::unique_ptr<SessionLockGrant> m_grant;
    Stage m_stage = Stage::Unlocked;
};
