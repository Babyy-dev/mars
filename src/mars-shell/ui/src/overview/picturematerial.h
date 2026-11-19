#pragma once

#include <QColor>
#include <QPointF>
#include <QRectF>
#include <QSGMaterial>
#include <QSizeF>

class QSGTexture;

struct PictureShape {
    QSizeF size;
    qreal radius = 0;
    QRectF clip;
    qreal clipRadius = 0;
    QPointF band;
    QColor tint = Qt::transparent;
    int taps = 1;
    QPointF pixelStep;
    qreal split = -1;

    static int tapsFor(double texelsPerPixel);
};

class PictureMaterial : public QSGMaterial
{
public:
    PictureMaterial();
    QSGMaterialType *type() const override;
    QSGMaterialShader *createShader(QSGRendererInterface::RenderMode mode) const override;
    int compare(const QSGMaterial *other) const override;

    QSGTexture *texture = nullptr;
    PictureShape shape;
};
