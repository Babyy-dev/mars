#pragma once

#include <QFileSystemWatcher>
#include <QLocalSocket>
#include <QObject>
#include <QString>

class CameraWant : public QObject
{
    Q_OBJECT
public:
    explicit CameraWant(QObject *parent = nullptr);

    void hold(const QString &socketPath);
    void letGo();

private:
    void reach();

    QString m_socketPath;
    QLocalSocket m_link;
    QFileSystemWatcher m_folderWatch;
};
