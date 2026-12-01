#pragma once

#include <QSGGeometry>
#include <QSGMaterial>
#include <array>

struct RoundedBoxVertex {
    std::array<float, 2> position;
    std::array<float, 2> local;
    std::array<float, 2> halfSize;
    std::array<float, 4> radii;
    std::array<float, 4> fill;
    std::array<float, 4> border;
    float borderWidth;
};

class RoundedBoxMaterial : public QSGMaterial
{
public:
    RoundedBoxMaterial();
    QSGMaterialType *type() const override;
    QSGMaterialShader *createShader(QSGRendererInterface::RenderMode mode) const override;
    int compare(const QSGMaterial *other) const override;

    static const QSGGeometry::AttributeSet &attributes();
};
