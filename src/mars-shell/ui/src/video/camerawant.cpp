#include "camerawant.h"

#include <QDir>
#include <QFileInfo>

CameraWant::CameraWant(QObject *parent) : QObject(parent)
{
    connect(&m_folderWatch, &QFileSystemWatcher::directoryChanged, this, &CameraWant::reach);
    connect(&m_link, &QLocalSocket::disconnected, this, &CameraWant::reach);
}

void CameraWant::hold(const QString &socketPath)
{
    if (socketPath == m_socketPath)
        return;
    letGo();
    m_socketPath = socketPath;
    const QString folder = QFileInfo(socketPath).absolutePath();
    QDir().mkpath(folder);
    m_folderWatch.addPath(folder);
    reach();
}

void CameraWant::letGo()
{
    m_socketPath.clear();
    if (!m_folderWatch.directories().isEmpty())
        m_folderWatch.removePaths(m_folderWatch.directories());
    m_link.abort();
}

void CameraWant::reach()
{
    if (m_socketPath.isEmpty() || m_link.state() != QLocalSocket::UnconnectedState ||
        !QFileInfo::exists(m_socketPath))
        return;
    m_link.connectToServer(m_socketPath);
}
