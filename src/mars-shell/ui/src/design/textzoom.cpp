#include "textzoom.h"

WindowTextZoom::WindowTextZoom(QQuickWindow *window) : QObject(window) {}

WindowTextZoom *WindowTextZoom::of(QQuickWindow *window)
{
    if (auto *zoom = window->findChild<WindowTextZoom *>(Qt::FindDirectChildrenOnly))
        return zoom;
    return new WindowTextZoom(window);
}

void WindowTextZoom::setFactor(qreal factor)
{
    if (qFuzzyCompare(factor, m_factor))
        return;
    m_factor = factor;
    Q_EMIT factorChanged();
}

TextZoomAttached::TextZoomAttached(QObject *owner) : QObject(owner)
{
    auto *item = qobject_cast<QQuickItem *>(owner);
    if (!item)
        return;
    connect(item, &QQuickItem::windowChanged, this, &TextZoomAttached::follow);
    follow(item->window());
}

void TextZoomAttached::follow(QQuickWindow *window)
{
    const qreal before = factor();
    disconnect(m_followed);
    m_zoom = window ? WindowTextZoom::of(window) : nullptr;
    if (m_zoom)
        m_followed = connect(m_zoom, &WindowTextZoom::factorChanged, this, &TextZoomAttached::factorChanged);
    if (!qFuzzyCompare(before, factor()))
        Q_EMIT factorChanged();
}

qreal TextZoomAttached::factor() const
{
    return m_zoom ? m_zoom->factor() : 1;
}

void TextZoomAttached::setFactor(qreal factor)
{
    if (m_zoom)
        m_zoom->setFactor(factor);
}

TextZoomAttached *TextZoom::qmlAttachedProperties(QObject *owner)
{
    return new TextZoomAttached(owner);
}
