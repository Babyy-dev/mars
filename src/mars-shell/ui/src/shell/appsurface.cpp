#include "appsurface.h"

#include <QEvent>
#include <QQuickWindow>
#include <QSurfaceFormat>

#include "shell.h"
#include "spring.h"

AppSurface::AppSurface(QObject *parent) : SurfaceItems(parent)
{
}

AppSurface::~AppSurface()
{
    destroyWindow();
}

void AppSurface::componentComplete()
{
    m_complete = true;
    contentItem()->setSize(QSizeF(width(), height()));
    sync();
}

void AppSurface::setName(const QString &n)
{
    if (n == m_name)
        return;
    m_name = n;
    if (m_window)
        m_window->setObjectName(n);
    Q_EMIT nameChanged();
}

void AppSurface::setTitle(const QString &t)
{
    if (t == m_title)
        return;
    m_title = t;
    if (m_window)
        m_window->setTitle(t);
    Q_EMIT titleChanged();
}

void AppSurface::setImplicitWidth(int w)
{
    if (w == m_size.width())
        return;
    m_size.setWidth(w);
    if (!m_window)
        contentItem()->setWidth(width());
    Q_EMIT sizeChanged();
}

void AppSurface::setImplicitHeight(int h)
{
    if (h == m_size.height())
        return;
    m_size.setHeight(h);
    if (!m_window)
        contentItem()->setHeight(height());
    Q_EMIT sizeChanged();
}

int AppSurface::width() const
{
    return m_window ? m_window->width() : (m_last.isValid() ? m_last : m_size).width();
}

int AppSurface::height() const
{
    return m_window ? m_window->height() : (m_last.isValid() ? m_last : m_size).height();
}

bool AppSurface::active() const
{
    return m_window && m_window->isActive();
}

void AppSurface::setShown(bool s)
{
    if (s == m_shown)
        return;
    m_shown = s;
    Q_EMIT shownChanged();
    if (s) {
        sync();
        return;
    }
    QMetaObject::invokeMethod(this, [this] {
        if (!m_shown)
            destroyWindow();
    }, Qt::QueuedConnection);
}

void AppSurface::raise()
{
    if (m_window) {
        m_window->raise();
        m_window->requestActivate();
    }
}

void AppSurface::sync()
{
    if (!m_complete)
        return;
    if (m_shown && !m_window)
        createWindow();
    else if (!m_shown && m_window)
        destroyWindow();
}

void AppSurface::createWindow()
{
    m_window = new QQuickWindow;
    QSurfaceFormat format = m_window->requestedFormat();
    format.setAlphaBufferSize(8);
    m_window->setFormat(format);
    m_window->setObjectName(m_name);
    m_window->setTitle(m_title);
    m_window->setColor(Qt::transparent);
    m_window->resize(m_last.isValid() ? m_last : m_size);
    m_window->installEventFilter(this);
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
    connect(m_window, &QWindow::activeChanged, this, &AppSurface::activeChanged);
    FrameClock::attach(m_window);
    m_window->setVisible(true);
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
}

void AppSurface::destroyWindow()
{
    if (!m_window)
        return;
    m_last = m_window->size();
    m_window->removeEventFilter(this);
    m_window->setVisible(false);
    contentItem()->setParentItem(nullptr);
    QQuickWindow *w = std::exchange(m_window, nullptr);
    delete w;
    contentItem()->setSize(QSizeF(width(), height()));
    Shell::instance()->scheduleTrim();
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
    Q_EMIT activeChanged();
}

bool AppSurface::eventFilter(QObject *o, QEvent *e)
{
    if (o == m_window && e->type() == QEvent::Close && e->spontaneous()) {
        e->ignore();
        QMetaObject::invokeMethod(this, [this] {
            setShown(false);
            Q_EMIT closed();
        }, Qt::QueuedConnection);
        return true;
    }
    return QObject::eventFilter(o, e);
}
