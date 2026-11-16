#include "softstrip.h"

#include <QLineF>
#include <algorithm>
#include <cmath>
#include <numbers>

namespace {

constexpr int kCapSteps = 10;
constexpr int kCurveSteps = 4;
constexpr double kSharpestJoin = 0.25;
constexpr double kAtLeast = 1e-6;

QSGGeometry::ColoredPoint2D vertex(QPointF at, const QColor &color, double alpha)
{
    const double a = std::clamp(color.alphaF() * alpha, 0.0, 1.0);
    QSGGeometry::ColoredPoint2D v;
    v.set(float(at.x()), float(at.y()), uchar(std::lround(color.red() * a)),
          uchar(std::lround(color.green() * a)), uchar(std::lround(color.blue() * a)),
          uchar(std::lround(255 * a)));
    return v;
}

QPointF unit(QPointF v)
{
    const double length = std::hypot(v.x(), v.y());
    return length < kAtLeast ? QPointF(0, 0) : v / length;
}

QPointF normalOf(QPointF direction) { return QPointF(-direction.y(), direction.x()); }

QPointF directionAt(const std::vector<StripPoint> &points, size_t i)
{
    const size_t before = i == 0 ? 0 : i - 1;
    const size_t after = std::min(i + 1, points.size() - 1);
    return unit(points[after].at - points[before].at);
}

QPointF joinNormal(const std::vector<StripPoint> &points, size_t i)
{
    const QPointF incoming = i == 0 ? directionAt(points, 0) : unit(points[i].at - points[i - 1].at);
    const QPointF outgoing =
        i + 1 == points.size() ? incoming : unit(points[i + 1].at - points[i].at);
    const QPointF average = unit(incoming + outgoing);
    const QPointF normal = normalOf(average.isNull() ? incoming : average);
    const double cosine = QPointF::dotProduct(normal, normalOf(incoming));
    return cosine < kSharpestJoin ? normalOf(incoming) : normal / cosine;
}

double offsetOf(const Lane &lane, double halfWidth) { return lane.across * halfWidth + lane.beyond; }

}

void SoftStrip::addQuad(const Vertex &a, const Vertex &b, const Vertex &c, const Vertex &d)
{
    m_vertices.insert(m_vertices.end(), {a, b, c, b, d, c});
}

void SoftStrip::addLine(const std::vector<StripPoint> &points, const std::vector<Lane> &lanes)
{
    if (points.size() < 2)
        return;
    std::vector<Vertex> previous;
    for (size_t i = 0; i < points.size(); ++i) {
        const StripPoint &p = points[i];
        const QPointF normal = joinNormal(points, i);
        std::vector<Vertex> row;
        for (const Lane &lane : lanes)
            row.push_back(vertex(p.at + normal * offsetOf(lane, p.halfWidth), p.color, lane.alpha));
        for (size_t k = 0; !previous.empty() && k + 1 < row.size(); ++k)
            addQuad(previous[k], previous[k + 1], row[k], row[k + 1]);
        previous = std::move(row);
    }
    addCap(points.front(), -directionAt(points, 0), lanes);
    addCap(points.back(), directionAt(points, points.size() - 1), lanes);
}

void SoftStrip::addCap(const StripPoint &end, QPointF outward, const std::vector<Lane> &lanes)
{
    std::vector<std::pair<double, double>> rings;
    for (const Lane &lane : lanes) {
        const double radius = offsetOf(lane, end.halfWidth);
        if (radius >= 0)
            rings.emplace_back(radius, lane.alpha);
    }
    std::sort(rings.begin(), rings.end());
    if (rings.empty())
        return;
    if (rings.front().first > 0)
        rings.insert(rings.begin(), {0.0, rings.front().second});
    const double start = std::atan2(outward.y(), outward.x()) - std::numbers::pi / 2;
    auto around = [&](int step, const std::pair<double, double> &ring) {
        const double angle = start + std::numbers::pi * step / kCapSteps;
        const QPointF at = end.at + QPointF(std::cos(angle), std::sin(angle)) * ring.first;
        return vertex(at, end.color, ring.second);
    };
    for (int step = 0; step < kCapSteps; ++step)
        for (size_t k = 0; k + 1 < rings.size(); ++k)
            addQuad(around(step, rings[k]), around(step, rings[k + 1]), around(step + 1, rings[k]),
                    around(step + 1, rings[k + 1]));
}

void SoftStrip::copyTo(QSGGeometry::ColoredPoint2D *out) const
{
    std::copy(m_vertices.begin(), m_vertices.end(), out);
}

std::vector<QPointF> smoothed(const QList<QPointF> &points)
{
    std::vector<QPointF> out;
    if (points.isEmpty())
        return out;
    out.push_back(points.front());
    for (qsizetype i = 1; i + 1 < points.size(); ++i) {
        const QPointF from = out.back();
        const QPointF control = points[i];
        const QPointF to = (points[i] + points[i + 1]) / 2;
        for (int step = 1; step <= kCurveSteps; ++step) {
            const double t = double(step) / kCurveSteps;
            out.push_back(from * (1 - t) * (1 - t) + control * 2 * t * (1 - t) + to * t * t);
        }
    }
    if (points.size() > 1)
        out.push_back(points.back());
    return out;
}
