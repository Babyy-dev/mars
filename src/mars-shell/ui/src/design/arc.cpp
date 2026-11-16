#include "arc.h"

#include <QPainter>
#include <QPainterPath>

namespace {

constexpr int kSixteenthsPerDegree = 16;
constexpr double kDegreesPerTurn = 360;

}

Arc::Arc(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAntialiasing(true);
    connect(this, &Arc::changed, this, [this] { update(); });
}

void Arc::paint(QPainter *p)
{
    const double size = std::min(width(), height());
    if (size <= m_line)
        return;
    const double r = size / 2 - m_line / 2;
    p->setRenderHint(QPainter::Antialiasing, true);
    QPen pen(m_color, m_line, Qt::SolidLine, Qt::RoundCap);
    p->setPen(pen);
    const QRectF box(width() / 2 - r, height() / 2 - r, 2 * r, 2 * r);
    const int clockwiseFromThreeOClock =
        -int(std::round(m_sweep * kDegreesPerTurn * kSixteenthsPerDegree));
    p->drawArc(box, 0, clockwiseFromThreeOClock);
}
