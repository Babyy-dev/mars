#include "roundedbox.h"

#include <QSGGeometryNode>
#include <algorithm>
#include <cmath>
#include <iterator>
#include <vector>

#include "roundedboxmaterial.h"

namespace {

constexpr qreal kEdgeReach = 1;
constexpr std::array<int, 6> kBandTriangles{0, 1, 2, 1, 3, 2};

using Premultiplied = std::array<float, 4>;

constexpr std::array<void (RoundedBox::*)(), 4> kCornerSignals{
    &RoundedBox::topLeftRadiusChanged, &RoundedBox::topRightRadiusChanged,
    &RoundedBox::bottomRightRadiusChanged, &RoundedBox::bottomLeftRadiusChanged};

struct ColourLine {
    qreal at;
    Premultiplied colour;
};

Premultiplied premultiplied(const QColor &colour)
{
    const float alpha = colour.alphaF();
    return {colour.redF() * alpha, colour.greenF() * alpha, colour.blueF() * alpha, alpha};
}

Premultiplied mixed(const Premultiplied &from, const Premultiplied &to, float t)
{
    Premultiplied out;
    std::ranges::transform(from, to, out.begin(),
                           [t](float a, float b) { return std::lerp(a, b, t); });
    return out;
}

Premultiplied colourAt(const QGradientStops &stops, qreal t)
{
    const auto after = std::ranges::upper_bound(stops, t, {}, &QGradientStop::first);
    if (after == stops.begin())
        return premultiplied(after->second);
    if (after == stops.end())
        return premultiplied(stops.last().second);
    const auto before = std::prev(after);
    const qreal share = (t - before->first) / (after->first - before->first);
    return mixed(premultiplied(before->second), premultiplied(after->second), float(share));
}

std::vector<ColourLine> colourLines(const QGradientStops &stops, qreal length)
{
    const qreal from = -kEdgeReach;
    const qreal to = length + kEdgeReach;
    std::vector<ColourLine> lines{{from, colourAt(stops, from / length)}};
    const bool blends = stops.size() > 1;
    for (const QGradientStop &stop : stops) {
        const qreal at = stop.first * length;
        if (blends && at > from && at < to)
            lines.push_back({at, premultiplied(stop.second)});
    }
    lines.push_back({to, colourAt(stops, to / length)});
    return lines;
}

QSGGeometryNode *boxNode()
{
    auto *node = new QSGGeometryNode;
    auto *geometry = new QSGGeometry(RoundedBoxMaterial::attributes(), 0, 0);
    geometry->setDrawingMode(QSGGeometry::DrawTriangles);
    node->setGeometry(geometry);
    node->setFlag(QSGNode::OwnsGeometry);
    node->setMaterial(new RoundedBoxMaterial);
    node->setFlag(QSGNode::OwnsMaterial);
    return node;
}

}

RoundedBox::RoundedBox(QQuickItem *parent)
    : QQuickItem(parent)
    , m_border(new RoundedBoxBorder(this))
{
    setFlag(ItemHasContents, true);
    connect(m_border, &RoundedBoxBorder::widthChanged, this, &QQuickItem::update);
    connect(m_border, &RoundedBoxBorder::colorChanged, this, &QQuickItem::update);
}

void RoundedBox::setColor(const QColor &color)
{
    if (color == m_color)
        return;
    m_color = color;
    Q_EMIT colorChanged();
    update();
}

void RoundedBox::setRadius(qreal radius)
{
    if (radius == m_radius)
        return;
    m_radius = radius;
    Q_EMIT radiusChanged();
    for (std::size_t corner = 0; corner < m_cornerRadii.size(); ++corner) {
        if (m_cornerRadii[corner] < 0)
            Q_EMIT(this->*kCornerSignals[corner])();
    }
    update();
}

qreal RoundedBox::cornerRadius(Concentric::Corner corner) const
{
    return m_cornerRadii[corner] < 0 ? m_radius : m_cornerRadii[corner];
}

void RoundedBox::setCornerRadius(Concentric::Corner corner, qreal radius)
{
    const qreal before = cornerRadius(corner);
    m_cornerRadii[corner] = radius;
    if (cornerRadius(corner) == before)
        return;
    Q_EMIT(this->*kCornerSignals[corner])();
    update();
}

void RoundedBox::setGradient(QQuickGradient *gradient)
{
    if (gradient == m_gradient)
        return;
    if (m_gradient)
        disconnect(m_gradient, nullptr, this, nullptr);
    m_gradient = gradient;
    if (gradient) {
        connect(gradient, &QQuickGradient::updated, this, &QQuickItem::update);
        connect(gradient, &QQuickGradient::orientationChanged, this, &QQuickItem::update);
    }
    Q_EMIT gradientChanged();
    update();
}

void RoundedBox::followCorners(Concentric *corners)
{
    m_concentric = corners;
    connect(corners, &Concentric::minimumChanged, this, &QQuickItem::update);
    connect(corners, &Concentric::cornersChanged, this, &QQuickItem::update);
}

Concentric::Radii RoundedBox::drawnRadii() const
{
    if (m_concentric && m_concentric->isNested())
        return m_concentric->corners();
    return {topLeftRadius(), topRightRadius(), bottomRightRadius(), bottomLeftRadius()};
}

QGradientStops RoundedBox::drawnStops() const
{
    const QGradientStops stops = m_gradient ? m_gradient->gradientStops() : QGradientStops{};
    return stops.isEmpty() ? QGradientStops{{0.0, m_color}} : stops;
}

bool RoundedBox::drawsNothing() const
{
    return !m_gradient && m_color.alpha() == 0 && m_border->color().alpha() == 0;
}

void RoundedBox::geometryChange(const QRectF &now, const QRectF &before)
{
    QQuickItem::geometryChange(now, before);
    if (now.size() != before.size())
        update();
}

QSGNode *RoundedBox::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    if (width() <= 0 || height() <= 0 || drawsNothing()) {
        delete old;
        return nullptr;
    }
    auto *node = old ? static_cast<QSGGeometryNode *>(old) : boxNode();

    const bool across = m_gradient && m_gradient->orientation() == QQuickGradient::Horizontal;
    const qreal length = across ? width() : height();
    const qreal breadth = across ? height() : width();
    const std::vector<ColourLine> lines = colourLines(drawnStops(), length);

    RoundedBoxVertex shape{};
    shape.halfSize = {float(width() / 2), float(height() / 2)};
    std::ranges::transform(drawnRadii(), shape.radii.begin(),
                           [](qreal radius) { return float(std::max(radius, 0.0)); });
    shape.border = premultiplied(m_border->color());
    shape.borderWidth = float(m_border->drawnWidth());

    QSGGeometry *geometry = node->geometry();
    const int bands = int(lines.size()) - 1;
    geometry->allocate(int(lines.size()) * 2, bands * int(kBandTriangles.size()));
    auto *vertices = static_cast<RoundedBoxVertex *>(geometry->vertexData());
    for (const ColourLine &line : lines) {
        for (const qreal side : {-kEdgeReach, breadth + kEdgeReach}) {
            const QPointF at = across ? QPointF(line.at, side) : QPointF(side, line.at);
            RoundedBoxVertex &vertex = *vertices++;
            vertex = shape;
            vertex.position = {float(at.x()), float(at.y())};
            vertex.local = {float(at.x() - width() / 2), float(at.y() - height() / 2)};
            vertex.fill = line.colour;
        }
    }
    quint16 *indices = geometry->indexDataAsUShort();
    for (int band = 0; band < bands; ++band) {
        const auto first = quint16(band * 2);
        for (const int offset : kBandTriangles)
            *indices++ = quint16(first + offset);
    }
    node->markDirty(QSGNode::DirtyGeometry);
    return node;
}
