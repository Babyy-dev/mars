#include "snap.h"

#include <QRectF>

void Snap::setSize(const QSizeF &size)
{
    if (size == m_size)
        return;
    m_size = size;
    Q_EMIT sizeChanged();
    land();
}

void Snap::setHeld(const QPointF &held)
{
    if (held == m_held)
        return;
    m_held = held;
    Q_EMIT heldChanged();
    land();
}

void Snap::setOthers(const QVariantList &others)
{
    if (others == m_others)
        return;
    m_others = others;
    m_boxes.clear();
    for (const QVariant &other : std::as_const(m_others)) {
        const QRectF box = other.toRectF();
        m_boxes.push_back({box.x(), box.y(), box.width(), box.height()});
    }
    Q_EMIT othersChanged();
    land();
}

void Snap::land()
{
    const arrangement::Spot spot =
        arrangement::landing(m_size.width(), m_size.height(), {m_held.x(), m_held.y()}, m_boxes);
    const QPointF landing(spot.x, spot.y);
    if (landing == m_landing)
        return;
    m_landing = landing;
    Q_EMIT landingChanged();
}
