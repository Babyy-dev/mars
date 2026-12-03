#include "leveltrace.h"

#include <QPainter>
#include <QPainterPath>

#include <algorithm>
#include <cmath>

namespace {

constexpr double kEdgeInsetPx = 1;
constexpr double kGuideLinePx = 1;
constexpr double kHalfPixel = 0.5;
constexpr double kDashLines = 2;
constexpr double kDashGapLines = 3;

}

LevelTrace::LevelTrace(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAntialiasing(true);
    connect(this, &LevelTrace::changed, this, [this] {
        update();
        point();
    });
    connect(this, &LevelTrace::pointerXChanged, this, &LevelTrace::point);
    connect(this, &QQuickItem::widthChanged, this, &LevelTrace::point);
    connect(this, &QQuickItem::heightChanged, this, &LevelTrace::point);
}

double LevelTrace::sampleGap() const
{
    return width() / std::max(1, m_span - 1);
}

QPointF LevelTrace::sampleAt(qsizetype index) const
{
    const double level = std::clamp(m_levels.at(index), 0.0, 1.0);
    const double samplesBack = double(m_levels.size() - 1 - index);
    return {width() - samplesBack * sampleGap(),
            height() - kEdgeInsetPx - level * (height() - 2 * kEdgeInsetPx)};
}

int LevelTrace::indexNearest(double x) const
{
    if (m_levels.isEmpty() || x < 0)
        return -1;
    const qsizetype newest = m_levels.size() - 1;
    const auto index = qsizetype(std::lround(double(newest) - (width() - x) / sampleGap()));
    return index < 0 ? -1 : int(std::min(index, newest));
}

void LevelTrace::point()
{
    const int index = indexNearest(m_pointerX);
    const QPointF at = index >= 0 ? sampleAt(index) : m_pointedAt;
    if (index == m_pointedIndex && at == m_pointedAt)
        return;
    m_pointedIndex = index;
    m_pointedAt = at;
    Q_EMIT pointedChanged();
}

void LevelTrace::paint(QPainter *p)
{
    p->setRenderHint(QPainter::Antialiasing, true);
    paintGuides(p);
    paintCurve(p);
}

void LevelTrace::paintGuides(QPainter *p) const
{
    QPen guidePen(m_guide, kGuideLinePx, Qt::SolidLine, Qt::FlatCap);
    p->setPen(guidePen);
    p->drawLine(QPointF(0, kHalfPixel), QPointF(width(), kHalfPixel));
    guidePen.setDashPattern({kDashLines, kDashGapLines});
    p->setPen(guidePen);
    const double middle = std::floor(height() / 2) + kHalfPixel;
    p->drawLine(QPointF(0, middle), QPointF(width(), middle));
    p->setPen(QPen(m_floor, kGuideLinePx, Qt::SolidLine, Qt::FlatCap));
    p->drawLine(QPointF(0, height() - kHalfPixel), QPointF(width(), height() - kHalfPixel));
}

void LevelTrace::paintCurve(QPainter *p) const
{
    if (m_levels.size() < 2)
        return;
    QPainterPath curve(sampleAt(0));
    for (qsizetype index = 1; index < m_levels.size(); ++index)
        curve.lineTo(sampleAt(index));
    QPainterPath area = curve;
    area.lineTo(width(), height());
    area.lineTo(sampleAt(0).x(), height());
    area.closeSubpath();
    p->fillPath(area, m_fill);
    p->setPen(QPen(m_color, m_line, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p->setBrush(Qt::NoBrush);
    p->drawPath(curve);
}
