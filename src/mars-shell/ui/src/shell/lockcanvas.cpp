#include "lockcanvas.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QLocalSocket>
#include <cerrno>
#include <chrono>
#include <fcntl.h>
#include <optional>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>

#include "shell.h"

using namespace Qt::StringLiterals;

namespace {

constexpr std::chrono::milliseconds kMovingFrameEvery{1000 / 60};
constexpr std::chrono::milliseconds kWavingFrameEvery{1000 / 20};
constexpr int kFramesShared = 2;
constexpr int kBytesPerPixel = 4;
constexpr int kBufferNameHashChars = 8;
constexpr int kLargestCanvasSide = 8192;

QString runtimeDir()
{
    const QString dir = qEnvironmentVariable("XDG_RUNTIME_DIR");
    return dir.isEmpty() ? u"/run/user/%1"_s.arg(::getuid()) : dir;
}

QString socketPathFor(const Shell &shell)
{
    const QString asked = qEnvironmentVariable("MARS_MEDIA_LOCK_SOCKET");
    if (!asked.isEmpty() || shell.dev())
        return asked;
    return QDir::homePath() + u"/.cache/mars-media/lock.sock"_s;
}

bool stillThere(QLocalSocket *peer)
{
    char byte;
    const ssize_t got = ::recv(int(peer->socketDescriptor()), &byte, 1, MSG_PEEK | MSG_DONTWAIT);
    return got > 0 || (got < 0 && (errno == EAGAIN || errno == EWOULDBLOCK));
}

std::optional<OffscreenScene::Press> pressNamed(const QByteArray &word)
{
    if (word == "down")
        return OffscreenScene::Press::Down;
    if (word == "move")
        return OffscreenScene::Press::Move;
    if (word == "up")
        return OffscreenScene::Press::Up;
    return std::nullopt;
}

}

LockCanvas::LockCanvas(QObject *parent) : QObject(parent)
{
    m_frameTimer.setSingleShot(true);
    connect(&m_frameTimer, &QTimer::timeout, this, &LockCanvas::drawFrame);
    connect(&m_server, &QLocalServer::newConnection, this, &LockCanvas::accept);
}

LockCanvas::~LockCanvas()
{
    end();
}

void LockCanvas::setContent(QQuickItem *content)
{
    if (content == m_content)
        return;
    m_content = content;
    if (m_content)
        m_content->setVisible(false);
    Q_EMIT contentChanged();
}

void LockCanvas::componentComplete()
{
    m_socketPath = socketPathFor(*Shell::instance());
    if (m_socketPath.isEmpty())
        return;
    const QByteArray hash = QCryptographicHash::hash(m_socketPath.toUtf8(), QCryptographicHash::Sha1)
                                .toHex()
                                .left(kBufferNameHashChars);
    m_bufferPath = runtimeDir() + u"/mars-ui-lock-%1.buf"_s.arg(QString::fromLatin1(hash));
    QDir().mkpath(QFileInfo(m_socketPath).absolutePath());
    QLocalServer::removeServer(m_socketPath);
    m_server.setSocketOptions(QLocalServer::UserAccessOption);
    if (!m_server.listen(m_socketPath))
        qWarning("lock canvas: can't listen on %s: %s", qPrintable(m_socketPath),
                 qPrintable(m_server.errorString()));
}

void LockCanvas::accept()
{
    while (QLocalSocket *socket = m_server.nextPendingConnection()) {
        if (m_peer && stillThere(m_peer)) {
            socket->abort();
            socket->deleteLater();
            continue;
        }
        end();
        m_peer = socket;
        socket->setParent(this);
        connect(socket, &QLocalSocket::readyRead, this, &LockCanvas::readLines);
        connect(socket, &QLocalSocket::disconnected, this, [this, socket] {
            if (socket == m_peer)
                end();
        });
    }
}

void LockCanvas::readLines()
{
    while (m_peer && m_peer->canReadLine()) {
        const QByteArray line = m_peer->readLine().trimmed();
        const QList<QByteArray> words = line.split(' ');
        if (!line.isEmpty())
            heard(words);
    }
}

void LockCanvas::heard(const QList<QByteArray> &words)
{
    const QByteArray &kind = words.first();
    if (kind == "hello" && words.size() == 3) {
        const QSize size(words[1].toInt(), words[2].toInt());
        if (size.width() > 0 && size.height() > 0 && size.width() <= kLargestCanvasSide
            && size.height() <= kLargestCanvasSide)
            begin(size);
    } else if (kind == "done" && words.size() == 2) {
        m_free.insert(words[1].toLongLong());
        if (m_waitingForBuffer)
            wantFrame();
    } else if (const auto press = pressNamed(kind); press && words.size() == 3 && m_scene) {
        m_held = *press != OffscreenScene::Press::Up;
        m_scene->press(*press, QPointF(words[1].toDouble(), words[2].toDouble()));
        wantFrame();
    }
}

void LockCanvas::begin(QSize size)
{
    m_scene.reset();
    unmapBuffer();
    if (!m_content || !mapBuffer(size))
        return;
    m_size = size;
    m_content->setVisible(true);
    m_scene = std::make_unique<OffscreenScene>(m_content, size);
    connect(m_scene.get(), &OffscreenScene::changed, this, &LockCanvas::wantFrame);
    send("buffer " + QFile::encodeName(m_bufferPath));
    Q_EMIT connectedChanged();
    wantFrame();
}

void LockCanvas::end()
{
    const bool was = connected();
    m_frameTimer.stop();
    m_held = false;
    m_scene.reset();
    if (m_content)
        m_content->setVisible(false);
    unmapBuffer();
    if (QLocalSocket *peer = m_peer) {
        m_peer = nullptr;
        peer->disconnect(this);
        peer->abort();
        peer->deleteLater();
    }
    if (was)
        Q_EMIT connectedChanged();
}

bool LockCanvas::mapBuffer(QSize size)
{
    const qsizetype frameBytes = qsizetype(size.width()) * size.height() * kBytesPerPixel;
    const QByteArray path = QFile::encodeName(m_bufferPath);
    const int fd = ::open(path.constData(), O_RDWR | O_CREAT | O_CLOEXEC, 0600);
    if (fd < 0)
        return false;
    const bool sized = ::ftruncate(fd, 0) == 0 && ::ftruncate(fd, kFramesShared * frameBytes) == 0;
    void *mapped = sized ? ::mmap(nullptr, size_t(kFramesShared * frameBytes),
                                  PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0)
                         : MAP_FAILED;
    ::close(fd);
    if (mapped == MAP_FAILED)
        return false;
    m_frames = static_cast<uchar *>(mapped);
    m_framesBytes = kFramesShared * frameBytes;
    m_free = {0, frameBytes};
    return true;
}

void LockCanvas::unmapBuffer()
{
    if (!m_frames)
        return;
    ::munmap(m_frames, size_t(m_framesBytes));
    m_frames = nullptr;
    m_framesBytes = 0;
    m_free.clear();
    m_waitingForBuffer = false;
    QFile::remove(m_bufferPath);
}

void LockCanvas::wantFrame()
{
    if (!m_scene)
        return;
    const auto every = m_held || m_scene->springsMoving() ? kMovingFrameEvery : kWavingFrameEvery;
    const auto since =
        std::chrono::milliseconds(m_sinceFrame.isValid() ? m_sinceFrame.elapsed() : every.count());
    const auto due = std::max(std::chrono::milliseconds(0), every - since);
    if (m_frameTimer.isActive() && m_frameTimer.remainingTimeAsDuration() <= due)
        return;
    m_frameTimer.start(due);
}

void LockCanvas::drawFrame()
{
    if (!m_scene || !m_frames)
        return;
    if (m_free.empty()) {
        m_waitingForBuffer = true;
        return;
    }
    m_waitingForBuffer = false;
    const qsizetype offset = *m_free.begin();
    const qsizetype stride = qsizetype(m_size.width()) * kBytesPerPixel;
    m_sinceFrame.start();
    if (!m_scene->drawInto(m_frames + offset, stride))
        return;
    m_free.erase(offset);
    send(u"frame %1 %2 %3 %4"_s.arg(offset).arg(m_size.width()).arg(m_size.height()).arg(stride)
             .toLatin1());
}

void LockCanvas::send(const QByteArray &line)
{
    if (m_peer)
        m_peer->write(line + '\n');
}
