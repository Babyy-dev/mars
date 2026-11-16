#pragma once

#include <QColor>
#include <QList>
#include <QPointF>
#include <QSGGeometry>
#include <vector>

struct Lane {
    double across;
    double beyond;
    double alpha;
};

struct StripPoint {
    QPointF at;
    double halfWidth;
    QColor color;
};

class SoftStrip
{
public:
    void addLine(const std::vector<StripPoint> &points, const std::vector<Lane> &lanes);
    int vertexCount() const { return int(m_vertices.size()); }
    void copyTo(QSGGeometry::ColoredPoint2D *out) const;

private:
    using Vertex = QSGGeometry::ColoredPoint2D;
    void addQuad(const Vertex &a, const Vertex &b, const Vertex &c, const Vertex &d);
    void addCap(const StripPoint &end, QPointF outward, const std::vector<Lane> &lanes);

    std::vector<Vertex> m_vertices;
};

std::vector<QPointF> smoothed(const QList<QPointF> &points);
