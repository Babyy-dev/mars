#include "blurarea.h"

#include "design/cornermath.h"

#include <QQuickWindow>
#include <QSet>
#include <cmath>

namespace {

QSet<BlurArea *> &blurAreas()
{
    static QSet<BlurArea *> all;
    return all;
}

}

BlurArea::BlurArea(QQuickItem *parent) : QQuickItem(parent)
{
    blurAreas().insert(this);
}

BlurArea::~BlurArea()
{
    blurAreas().remove(this);
}

void BlurArea::itemChange(ItemChange change, const ItemChangeData &data)
{
    QQuickItem::itemChange(change, data);
    if ((change == ItemSceneChange || change == ItemVisibleHasChanged) && window())
        window()->update();
}

void BlurArea::setRadius(double r)
{
    if (r == m_radius)
        return;
    m_radius = r;
    Q_EMIT radiusChanged();
    if (window())
        window()->update();
}

void BlurArea::setActive(bool a)
{
    if (a == m_active)
        return;
    m_active = a;
    Q_EMIT activeChanged();
    if (window())
        window()->update();
}

QList<BlurArea *> BlurArea::in(QQuickWindow *window)
{
    QList<BlurArea *> out;
    for (BlurArea *area : std::as_const(blurAreas()))
        if (area->window() == window)
            out.append(area);
    return out;
}

bool BlurArea::hiddenByAncestor() const
{
    for (const QQuickItem *item = this; item; item = item->parentItem()) {
        if (item->opacity() <= 0)
            return true;
        const QVariant gate = item->property("blurGate");
        if (gate.isValid() && !gate.toBool())
            return true;
    }
    return false;
}

void BlurArea::addTo(QRegion &region) const
{
    if (!m_active || !isVisible() || width() <= 0 || height() <= 0 || hiddenByAncestor())
        return;
    const QRectF bounds = mapRectToScene(QRectF(0, 0, width(), height()));
    const double scale = bounds.width() / width();
    const double radius =
        std::min({m_radius * scale, bounds.width() / 2, bounds.height() / 2});
    const int left = int(std::lround(bounds.left())), right = int(std::lround(bounds.right()));
    const int top = int(std::lround(bounds.top())), bottom = int(std::lround(bounds.bottom()));
    const double power = corners::power(radius, std::min(bounds.width(), bounds.height()) / 2);
    const int cornerRows = int(std::ceil(radius));
    for (int row = 0; row < cornerRows && top + row < bottom - row; ++row) {
        const int inset =
            int(std::lround(corners::rowInset(radius, power, radius - (row + 0.5))));
        const int rowWidth = right - left - 2 * inset;
        region += QRect(left + inset, top + row, rowWidth, 1);
        region += QRect(left + inset, bottom - 1 - row, rowWidth, 1);
    }
    if (bottom - top > 2 * cornerRows)
        region += QRect(left, top + cornerRows, right - left, bottom - top - 2 * cornerRows);
}
