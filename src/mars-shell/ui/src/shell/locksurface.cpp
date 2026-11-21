#include "locksurface.h"

#include <QGuiApplication>
#include <QScreen>

#include "framepacer.h"
#include "frametiming.h"
#include "sessionlock.h"
#include "shell.h"
#include "spring.h"

LockSurface::LockSurface(QObject *parent) : SurfaceItems(parent)
{
    connect(SessionLock::instance(), &SessionLock::stageChanged, this, [this] {
        QMetaObject::invokeMethod(this, &LockSurface::followLock, Qt::QueuedConnection);
    });
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, &LockSurface::screenRemoved);
}

LockSurface::~LockSurface()
{
    destroyWindow();
}

void LockSurface::componentComplete()
{
    m_complete = true;
    contentItem()->setSize(QSizeF(width(), height()));
    followLock();
}

void LockSurface::setOutput(const QString &output)
{
    if (output == m_output)
        return;
    m_output = output;
    destroyWindow();
    Q_EMIT outputChanged();
    Q_EMIT sizeChanged();
    QMetaObject::invokeMethod(this, &LockSurface::followLock, Qt::QueuedConnection);
}

QScreen *LockSurface::targetScreen() const
{
    for (QScreen *screen : QGuiApplication::screens())
        if (screen->name() == m_output)
            return screen;
    return nullptr;
}

int LockSurface::width() const
{
    if (m_window)
        return m_window->width();
    QScreen *screen = targetScreen();
    return screen ? screen->geometry().width() : 0;
}

int LockSurface::height() const
{
    if (m_window)
        return m_window->height();
    QScreen *screen = targetScreen();
    return screen ? screen->geometry().height() : 0;
}

void LockSurface::followLock()
{
    if (!m_complete)
        return;
    if (!SessionLock::instance()->held()) {
        destroyWindow();
        return;
    }
    if (!m_window)
        createWindow();
}

void LockSurface::screenRemoved(QScreen *screen)
{
    if (screen == m_screen)
        destroyWindow();
}

void LockSurface::createWindow()
{
    QScreen *screen = targetScreen();
    if (!screen)
        return;
    m_window = new QQuickWindow;
    m_window->setObjectName(QStringLiteral("lock-") + m_output);
    m_window->setColor(Qt::black);
    m_window->setFlags(Qt::FramelessWindowHint);
    m_window->setScreen(screen);
    m_window->setGeometry(screen->geometry());
    m_screen = screen;

    contentItem()->setParentItem(m_window->contentItem());
    contentItem()->setSize(m_window->size());
    connect(m_window, &QWindow::widthChanged, this, [this](int w) {
        contentItem()->setWidth(w);
        Q_EMIT sizeChanged();
    });
    connect(m_window, &QWindow::heightChanged, this, [this](int h) {
        contentItem()->setHeight(h);
        Q_EMIT sizeChanged();
    });
    connect(m_window, &QWindow::activeChanged, this, &LockSurface::activeChanged);
    m_swapped = false;
    connect(
        m_window, &QQuickWindow::frameSwapped, this,
        [this] {
            if (m_swapped)
                return;
            m_swapped = true;
            QMetaObject::invokeMethod(this, &LockSurface::firstFrame, Qt::QueuedConnection);
        },
        Qt::DirectConnection);
    FrameTiming::attach(m_window, m_window->objectName());
    FrameClock::attach(m_window);
    FramePacer::attachIf(m_window, FramePacer::Latency::Usual);

    m_window->create();
    if (!SessionLock::instance()->placeOnLock(m_window)) {
        destroyWindow();
        return;
    }
    m_window->setVisible(true);
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
}

void LockSurface::destroyWindow()
{
    if (!m_window)
        return;
    m_window->setVisible(false);
    contentItem()->setParentItem(nullptr);
    QQuickWindow *window = std::exchange(m_window, nullptr);
    m_screen = nullptr;
    delete window;
    contentItem()->setSize(QSizeF(width(), height()));
    Shell::instance()->scheduleTrim();
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
    Q_EMIT activeChanged();
}
