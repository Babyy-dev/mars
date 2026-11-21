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

namespace {

std::vector<arrangement::Box> boxesOf(const QVariantList &rects)
{
    std::vector<arrangement::Box> boxes;
    boxes.reserve(rects.size());
    for (const QVariant &rect : rects) {
        const QRectF box = rect.toRectF();
        boxes.push_back({box.x(), box.y(), box.width(), box.height()});
    }
    return boxes;
}

}

void Snap::setOthers(const QVariantList &others)
{
    if (others == m_others)
        return;
    m_others = others;
    m_boxes = boxesOf(m_others);
    Q_EMIT othersChanged();
    land();
}

void Snap::setAvoiding(const QVariantList &avoiding)
{
    if (avoiding == m_avoiding)
        return;
    m_avoiding = avoiding;
    m_avoidedBoxes = boxesOf(m_avoiding);
    Q_EMIT avoidingChanged();
    land();
}

void Snap::land()
{
    const arrangement::Spot spot =
        arrangement::landing(m_size.width(), m_size.height(), {m_held.x(), m_held.y()}, m_boxes,
                             m_avoidedBoxes);
    const QPointF landing(spot.x, spot.y);
    if (landing == m_landing)
        return;
    m_landing = landing;
    Q_EMIT landingChanged();
}
