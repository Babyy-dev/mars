#include "inkstroke.h"

#include <QSGGeometryNode>
#include <QSGVertexColorMaterial>
#include <algorithm>
#include <cmath>
#include <numbers>

#include "softstrip.h"

namespace {

constexpr double kBlur = 10;
constexpr double kBodyHalfWidth = 6;
constexpr double kBodyAlpha = 0.75;
constexpr double kHeadHalfWidth = 15;
constexpr double kHeadAlpha = 0.6;
constexpr int kHeadShare = 4;
constexpr qsizetype kHeadLeast = 3;
constexpr double kThinnest = 5;
constexpr double kWidening = 11;
constexpr double kWideningPower = 1.6;
constexpr double kEdge = 0.5;

double blurredPeak(double halfWidth)
{
    const double sigma = kBlur / 2;
    return std::erf(halfWidth / (sigma * std::numbers::sqrt2));
}

std::vector<Lane> glowLanes(double halfWidth)
{
    const double peak = blurredPeak(halfWidth);
    return {{-1, -kBlur, 0}, {-1, 0, 0.5}, {0, 0, peak}, {1, 0, 0.5}, {1, kBlur, 0}};
}

std::vector<StripPoint> evenStrip(const std::vector<QPointF> &at, double halfWidth,
                                  const QColor &color)
{
    std::vector<StripPoint> out;
    out.reserve(at.size());
    for (const QPointF &p : at)
        out.push_back({p, halfWidth, color});
    return out;
}

QColor mixed(const QColor &from, const QColor &to, double t)
{
    return QColor::fromRgbF(float(from.redF() + (to.redF() - from.redF()) * t),
                            float(from.greenF() + (to.greenF() - from.greenF()) * t),
                            float(from.blueF() + (to.blueF() - from.blueF()) * t),
                            float(from.alphaF() + (to.alphaF() - from.alphaF()) * t));
}

QColor withAlpha(QColor color, double alpha)
{
    color.setAlphaF(float(color.alphaF() * alpha));
    return color;
}

}

InkStroke::InkStroke(QQuickItem *parent) : QQuickItem(parent)
{
    setFlag(ItemHasContents, true);
    connect(this, &InkStroke::looksChanged, this, &QQuickItem::update);
}

void InkStroke::setPoints(const QList<QPointF> &points)
{
    m_points = points;
    Q_EMIT pointsChanged();
    update();
}

void InkStroke::add(QPointF point)
{
    m_points.append(point);
    Q_EMIT pointsChanged();
    update();
}

void InkStroke::clear()
{
    if (m_points.isEmpty())
        return;
    m_points.clear();
    Q_EMIT pointsChanged();
    update();
}

QSGNode *InkStroke::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    auto *node = static_cast<QSGGeometryNode *>(old);
    if (!node) {
        node = new QSGGeometryNode;
        node->setGeometry(
            new QSGGeometry(QSGGeometry::defaultAttributes_ColoredPoint2D(), 0));
        node->setFlag(QSGNode::OwnsGeometry);
        node->setMaterial(new QSGVertexColorMaterial);
        node->setFlag(QSGNode::OwnsMaterial);
    }
    SoftStrip strip;
    const qsizetype n = m_points.size();
    if (n > 1) {
        strip.addLine(evenStrip(smoothed(m_points), kBodyHalfWidth, withAlpha(m_tail, kBodyAlpha)),
                      glowLanes(kBodyHalfWidth));
        const QList<QPointF> head = m_points.last(std::min(n, std::max(kHeadLeast, n / kHeadShare)));
        strip.addLine(evenStrip(smoothed(head), kHeadHalfWidth, withAlpha(m_head, kHeadAlpha)),
                      glowLanes(kHeadHalfWidth));
        std::vector<StripPoint> tapered;
        for (qsizetype i = 0; i < n; ++i) {
            const double t = double(i) / double(n - 1);
            const double width = kThinnest + kWidening * std::pow(t, kWideningPower);
            tapered.push_back({m_points[i], width / 2, mixed(m_tail, m_head, t * t)});
        }
        strip.addLine(tapered, {{-1, -kEdge, 0}, {-1, kEdge, 1}, {1, -kEdge, 1}, {1, kEdge, 0}});
    }
    QSGGeometry *geometry = node->geometry();
    geometry->setDrawingMode(QSGGeometry::DrawTriangles);
    geometry->allocate(strip.vertexCount());
    strip.copyTo(geometry->vertexDataAsColoredPoint2D());
    node->markDirty(QSGNode::DirtyGeometry);
    return node;
}
