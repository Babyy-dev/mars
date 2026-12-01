#pragma once

#include <QColor>
#include <QPointer>
#include <QQuickItem>
#include <QtQml/qqmlregistration.h>
#include <QtQuick/private/qquickrectangle_p.h>

#include "concentric.h"
#include "roundedboxborder.h"

class RoundedBox : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
    Q_PROPERTY(qreal radius READ radius WRITE setRadius NOTIFY radiusChanged)
    Q_PROPERTY(qreal topLeftRadius READ topLeftRadius WRITE setTopLeftRadius NOTIFY
                   topLeftRadiusChanged)
    Q_PROPERTY(qreal topRightRadius READ topRightRadius WRITE setTopRightRadius NOTIFY
                   topRightRadiusChanged)
    Q_PROPERTY(qreal bottomRightRadius READ bottomRightRadius WRITE setBottomRightRadius NOTIFY
                   bottomRightRadiusChanged)
    Q_PROPERTY(qreal bottomLeftRadius READ bottomLeftRadius WRITE setBottomLeftRadius NOTIFY
                   bottomLeftRadiusChanged)
    Q_PROPERTY(RoundedBoxBorder *border READ border CONSTANT)
    Q_PROPERTY(QQuickGradient *gradient READ gradient WRITE setGradient NOTIFY gradientChanged)
public:
    explicit RoundedBox(QQuickItem *parent = nullptr);

    QColor color() const { return m_color; }
    void setColor(const QColor &color);
    qreal radius() const { return m_radius; }
    void setRadius(qreal radius);
    qreal topLeftRadius() const { return cornerRadius(Concentric::TopLeft); }
    void setTopLeftRadius(qreal radius) { setCornerRadius(Concentric::TopLeft, radius); }
    qreal topRightRadius() const { return cornerRadius(Concentric::TopRight); }
    void setTopRightRadius(qreal radius) { setCornerRadius(Concentric::TopRight, radius); }
    qreal bottomRightRadius() const { return cornerRadius(Concentric::BottomRight); }
    void setBottomRightRadius(qreal radius) { setCornerRadius(Concentric::BottomRight, radius); }
    qreal bottomLeftRadius() const { return cornerRadius(Concentric::BottomLeft); }
    void setBottomLeftRadius(qreal radius) { setCornerRadius(Concentric::BottomLeft, radius); }
    RoundedBoxBorder *border() const { return m_border; }
    QQuickGradient *gradient() const { return m_gradient; }
    void setGradient(QQuickGradient *gradient);
    void followCorners(Concentric *corners);

Q_SIGNALS:
    void colorChanged();
    void radiusChanged();
    void topLeftRadiusChanged();
    void topRightRadiusChanged();
    void bottomRightRadiusChanged();
    void bottomLeftRadiusChanged();
    void gradientChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
    void geometryChange(const QRectF &now, const QRectF &before) override;

private:
    qreal cornerRadius(Concentric::Corner corner) const;
    void setCornerRadius(Concentric::Corner corner, qreal radius);
    Concentric::Radii drawnRadii() const;
    QGradientStops drawnStops() const;
    bool drawsNothing() const;

    QColor m_color = Qt::white;
    qreal m_radius = 0;
    Concentric::Radii m_cornerRadii{-1, -1, -1, -1};
    RoundedBoxBorder *m_border;
    QPointer<QQuickGradient> m_gradient;
    Concentric *m_concentric = nullptr;
};
