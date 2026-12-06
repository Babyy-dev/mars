#pragma once

#include <QFileSystemWatcher>
#include <QObject>
#include <QPointer>
#include <QTimer>

class QQmlApplicationEngine;

class QmlHotReload : public QObject
{
public:
    static bool requested();
    QmlHotReload(QQmlApplicationEngine *engine, const QString &root, QObject *parent);
    ~QmlHotReload() override;
    bool start();

private:
    void watchTree();
    void reload();

    QQmlApplicationEngine *m_engine;
    QString m_rootType;
    QString m_sourceRoot;
    QString m_mirror;
    QFileSystemWatcher m_watcher;
    QTimer m_debounce;
    QString m_changed;
    QPointer<QObject> m_root;
};
