#include "pixelsnap.h"

#include <QMatrix4x4>
#include <QQuickWindow>
#include <cmath>

namespace {

double gridShift(double logical, double ratio)
{
    const double device = logical * ratio;
    return (std::round(device) - device) / ratio;
}

}

void PixelOffset::applyTo(QMatrix4x4 *matrix) const
{
    matrix->translate(float(m_offset.x()), float(m_offset.y()));
}

void PixelOffset::setOffset(QPointF offset)
{
    if (offset == m_offset)
        return;
    m_offset = offset;
    update();
}

PixelSnap::PixelSnap(QQuickItem *item)
    : QObject(item)
    , m_item(item)
    , m_offset(new PixelOffset(this))
{
    connect(item, &QQuickItem::windowChanged, this, &PixelSnap::follow);
}

PixelSnap *PixelSnap::qmlAttachedProperties(QObject *object)
{
    return new PixelSnap(qobject_cast<QQuickItem *>(object));
}

void PixelSnap::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    if (active && !m_offsetApplied) {
        m_offset->appendToItem(m_item);
        m_offsetApplied = true;
    }
    follow();
    Q_EMIT activeChanged();
}

void PixelSnap::follow()
{
    QQuickWindow *window = m_active ? m_item->window() : nullptr;
    if (window != m_window) {
        if (m_window)
            disconnect(m_window, nullptr, this, nullptr);
        m_window = window;
        if (window) {
            connect(window, &QQuickWindow::afterAnimating, this, &PixelSnap::place);
            connect(window, &QQuickWindow::frameSwapped, this, &PixelSnap::place,
                    Qt::QueuedConnection);
        }
    }
    place();
}

void PixelSnap::place()
{
    QQuickItem *parent = m_item->parentItem();
    if (!m_window || !parent) {
        m_offset->setOffset({});
        return;
    }
    const double ratio = m_window->effectiveDevicePixelRatio();
    const QPointF scene = parent->mapToScene(m_item->position());
    m_offset->setOffset({gridShift(scene.x(), ratio), gridShift(scene.y(), ratio)});
}
