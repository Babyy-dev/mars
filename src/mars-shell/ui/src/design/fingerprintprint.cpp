#include "fingerprintprint.h"

#include <QPainter>
#include <QQuickWindow>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <numbers>

namespace {

constexpr double kBoxLeft = 10, kBoxTop = 4, kBoxWidth = 100, kBoxHeight = 128;
constexpr double kOvalX = 60, kOvalY = 66, kOvalRadiusX = 48, kOvalRadiusY = 60, kOvalFloor = 121;
constexpr double kOrderX = 60, kOrderY = 62, kOrderRadiusX = 47, kOrderRadiusY = 60;
constexpr double kOrderJitter = 0.08;

constexpr int kMostRings = 12, kLeastRings = 3;
constexpr double kRingStep = 4.15;
constexpr double kRingSpan = kRingStep * (kMostRings - 1);
constexpr double kLeastRingGapPx = 2.6;
constexpr double kLineUnits = 2.3;
constexpr double kLeastLinePx = 1.3;
constexpr double kPointSpacing = 1.1;
constexpr int kLeastPoints = 10;
constexpr double kShortestPiece = 7;
constexpr double kGapLeast = 3.6, kGapSpread = 3;
constexpr int kMostGaps = 4;
constexpr double kSmallScale = 0.2;
constexpr double kSmallFirstPlace = 2;
constexpr double kSmallLeastRingGapPx = 2.4;
constexpr int kSmallMostGaps = 1;
constexpr double kSmallGapsFrom = 4;
constexpr double kSmallGapWiden = 3.5;
constexpr double kSmallLinePx = 1.2;
constexpr double kDegrees = 180 / std::numbers::pi;

constexpr std::uint64_t kSeed = 17, kSeedFactor = 9301, kSeedStep = 49297, kSeedRange = 233280;

class Uneven
{
public:
    double next()
    {
        m_state = (m_state * kSeedFactor + kSeedStep) % kSeedRange;
        return double(m_state) / kSeedRange;
    }

private:
    std::uint64_t m_state = kSeed;
};

struct Piece
{
    std::vector<QPointF> points;
    double order = 0;
};

struct Gap
{
    double from, to;
};

struct Cuts
{
    double from;
    int most;
    double widen;
};

struct Shape
{
    int rings;
    FingerprintPrint::Size size;
};

bool insideOval(QPointF point)
{
    const double dx = (point.x() - kOvalX) / kOvalRadiusX;
    const double dy = (point.y() - kOvalY) / kOvalRadiusY;
    return dx * dx + dy * dy <= 1 && point.y() < kOvalFloor;
}

std::vector<QPointF> ringPoints(double place)
{
    const double radiusX = 2.2 + place * kRingStep, radiusY = radiusX * 1.2 + 0.8;
    const double centreX = 59.5 + place * 0.4, centreY = 57 + place * 0.85;
    const double channel = 112 + place * 6.5;
    const double opening = place == 0 ? 190 : place < 8 ? std::max(9.0, 34 - place * 3.4) : 0;
    const double from = channel + opening / 2, to = channel + 360 - opening / 2;
    const int steps = std::max(
        kLeastPoints,
        int(std::ceil((to - from) / 360 * std::numbers::pi * (radiusX + radiusY) / kPointSpacing)));
    std::vector<QPointF> points;
    points.reserve(std::size_t(steps) + 1);
    for (int k = 0; k <= steps; ++k) {
        const double angle = (from + (to - from) * k / steps) / kDegrees;
        const double wobble = 1 + 0.035 * std::sin(2 * angle + place * 0.9) +
                              0.02 * std::sin(3 * angle - place * 0.5);
        points.emplace_back(centreX + radiusX * wobble * std::cos(angle),
                            centreY + radiusY * wobble * std::sin(angle));
    }
    return points;
}

int gapsOn(double place)
{
    return place < 2 ? 0 : place < 4 ? 2 : place < 7 ? 3 : 4;
}

std::vector<double> lengthsAlong(const std::vector<QPointF> &points)
{
    std::vector<double> along{0};
    for (std::size_t k = 1; k < points.size(); ++k)
        along.push_back(along.back() + std::hypot(points[k].x() - points[k - 1].x(),
                                                  points[k].y() - points[k - 1].y()));
    return along;
}

void cutRing(double place, Cuts cuts, Uneven &uneven, std::vector<Piece> &pieces)
{
    const std::vector<QPointF> points = ringPoints(place);
    const std::vector<double> along = lengthsAlong(points);
    const double total = along.back();
    const int count = place < cuts.from ? 0 : std::min(gapsOn(place), cuts.most);
    std::vector<Gap> gaps;
    for (int j = 0; j < count; ++j) {
        const double centre = total * (j + 0.5 + (uneven.next() - 0.5) * 0.55) / count;
        const double wide = (kGapLeast + uneven.next() * kGapSpread) * cuts.widen;
        gaps.push_back({centre - wide / 2, centre + wide / 2});
    }
    std::vector<QPointF> current;
    double startedAt = 0;
    const auto finishPiece = [&](std::size_t end) {
        if (current.size() > 2 && along[end - 1] - startedAt >= kShortestPiece)
            pieces.push_back({current, 0});
        current.clear();
    };
    for (std::size_t k = 0; k < points.size(); ++k) {
        const bool inGap = std::any_of(gaps.begin(), gaps.end(), [&](const Gap &gap) {
            return along[k] > gap.from && along[k] < gap.to;
        });
        if (inGap || !insideOval(points[k])) {
            if (!current.empty())
                finishPiece(k);
            continue;
        }
        if (current.empty())
            startedAt = along[k];
        current.push_back(points[k]);
    }
    if (!current.empty())
        finishPiece(points.size());
}

double orderOf(const Piece &piece, Uneven &uneven)
{
    const QPointF middle = piece.points[piece.points.size() >> 1];
    const double angle = std::atan2(middle.y() - kOrderY, middle.x() - kOrderX);
    const double reach =
        std::hypot((middle.x() - kOrderX) / kOrderRadiusX, (middle.y() - kOrderY) / kOrderRadiusY);
    const double lobes = 1 + 0.22 * std::sin(2 * angle + 0.6) + 0.12 * std::sin(3 * angle + 2.1);
    return reach * lobes + uneven.next() * kOrderJitter;
}

std::vector<QPainterPath> shapedRidges(Shape shape)
{
    Uneven uneven;
    const bool small = shape.size == FingerprintPrint::Size::Small;
    const double firstPlace = small ? kSmallFirstPlace : 0;
    const double placeStep = (kMostRings - 1 - firstPlace) / (shape.rings - 1);
    const Cuts cuts = small ? Cuts{kSmallGapsFrom, kSmallMostGaps, kSmallGapWiden}
                            : Cuts{0, kMostGaps, placeStep};
    std::vector<Piece> pieces;
    for (int i = 0; i < shape.rings; ++i)
        cutRing(firstPlace + i * placeStep, cuts, uneven, pieces);
    for (Piece &piece : pieces)
        piece.order = orderOf(piece, uneven);
    std::stable_sort(pieces.begin(), pieces.end(),
                     [](const Piece &a, const Piece &b) { return a.order < b.order; });
    std::vector<QPainterPath> ridges;
    ridges.reserve(pieces.size());
    for (const Piece &piece : pieces) {
        QPainterPath path(piece.points.front());
        for (std::size_t k = 1; k < piece.points.size(); ++k)
            path.lineTo(piece.points[k]);
        ridges.push_back(path);
    }
    return ridges;
}

Shape shapeFitting(double unitScale)
{
    if (unitScale >= kSmallScale) {
        const int rings = int(kRingSpan * unitScale / kLeastRingGapPx) + 1;
        return {std::clamp(rings, kLeastRings, kMostRings), FingerprintPrint::Size::Full};
    }
    const double span = kRingSpan - kSmallFirstPlace * kRingStep;
    const int rings = int(span * unitScale / kSmallLeastRingGapPx) + 1;
    return {std::clamp(rings, kLeastRings, kMostRings), FingerprintPrint::Size::Small};
}

const std::vector<QPainterPath> &ridgesFor(Shape shape)
{
    static std::array<std::array<std::vector<QPainterPath>, kMostRings + 1>, 2> shaped;
    const std::size_t look = shape.size == FingerprintPrint::Size::Small ? 1 : 0;
    std::vector<QPainterPath> &ridges = shaped[look][std::size_t(shape.rings)];
    if (ridges.empty())
        ridges = shapedRidges(shape);
    return ridges;
}

}

FingerprintPrint::FingerprintPrint(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAntialiasing(true);
}

void FingerprintPrint::setLit(double lit)
{
    const double clamped = std::clamp(lit, 0.0, 1.0);
    if (clamped == m_lit)
        return;
    m_lit = clamped;
    Q_EMIT litChanged();
    update();
}

void FingerprintPrint::setInk(const QColor &ink)
{
    if (ink == m_ink)
        return;
    m_ink = ink;
    Q_EMIT inkChanged();
    update();
}

void FingerprintPrint::setAccent(const QColor &accent)
{
    if (accent == m_accent)
        return;
    m_accent = accent;
    Q_EMIT accentChanged();
    update();
}

double FingerprintPrint::unitScale() const
{
    return std::min(width() / kBoxWidth, height() / kBoxHeight);
}

void FingerprintPrint::shapeRidges()
{
    const Shape shape = shapeFitting(unitScale());
    if (shape.rings == m_rings && shape.size == m_size)
        return;
    m_rings = shape.rings;
    m_size = shape.size;
    m_ridges = &ridgesFor(shape);
}

double FingerprintPrint::lineUnits(double scale) const
{
    if (m_size == Size::Full)
        return std::max(kLineUnits, kLeastLinePx / scale);
    const double ratio = window() ? window()->effectiveDevicePixelRatio() : 1;
    return std::max(1.0, std::round(kSmallLinePx * ratio)) / ratio / scale;
}

void FingerprintPrint::geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry)
{
    QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
    if (newGeometry.size() == oldGeometry.size())
        return;
    shapeRidges();
    update();
}

void FingerprintPrint::paint(QPainter *p)
{
    const double scale = unitScale();
    if (scale <= 0 || !m_ridges)
        return;
    const std::vector<QPainterPath> &ridges = *m_ridges;
    p->setRenderHint(QPainter::Antialiasing, true);
    p->translate(width() / 2 - (kBoxLeft + kBoxWidth / 2) * scale,
                 height() / 2 - (kBoxTop + kBoxHeight / 2) * scale);
    p->scale(scale, scale);
    const double line = lineUnits(scale);
    const QPen inkPen(m_ink, line, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    QPen litPen = inkPen;
    const double litPieces = m_lit * double(ridges.size());
    for (std::size_t i = 0; i < ridges.size(); ++i) {
        const double shine = std::clamp(litPieces - double(i), 0.0, 1.0);
        if (shine < 1 && m_ink.alpha() > 0)
            p->strokePath(ridges[i], inkPen);
        if (shine <= 0)
            continue;
        QColor shade = m_accent;
        shade.setAlphaF(float(m_accent.alphaF() * shine));
        litPen.setColor(shade);
        p->strokePath(ridges[i], litPen);
    }
}
