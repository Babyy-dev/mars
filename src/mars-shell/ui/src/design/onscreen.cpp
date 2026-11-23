#include "onscreen.h"

#include <QEvent>

OnScreen::OnScreen(QQuickItem *item)
    : QObject(item)
    , m_item(item)
{
    connect(item, &QQuickItem::windowChanged, this, &OnScreen::follow);
    connect(item, &QQuickItem::visibleChanged, this, &OnScreen::check);
    follow();
}

OnScreen *OnScreen::qmlAttachedProperties(QObject *object)
{
    return new OnScreen(qobject_cast<QQuickItem *>(object));
}

bool OnScreen::eventFilter(QObject *watched, QEvent *event)
{
    if (event->type() == QEvent::Expose)
        check();
    return QObject::eventFilter(watched, event);
}

void OnScreen::follow()
{
    QQuickWindow *window = m_item->window();
    if (window != m_window) {
        if (m_window) {
            m_window->removeEventFilter(this);
            disconnect(m_window, nullptr, this, nullptr);
        }
        m_window = window;
        if (window) {
            window->installEventFilter(this);
            connect(window, &QWindow::visibleChanged, this, &OnScreen::check);
        }
    }
    check();
}

void OnScreen::check()
{
    const bool shown =
        m_window && m_item->isVisible() && m_window->isVisible() && m_window->isExposed();
    if (shown == m_shown)
        return;
    m_shown = shown;
    Q_EMIT shownChanged();
}
