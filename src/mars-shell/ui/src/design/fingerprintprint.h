#pragma once

#include <QColor>
#include <QPainterPath>
#include <QQuickPaintedItem>
#include <QtQml/qqmlregistration.h>
#include <vector>

class FingerprintPrint : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(double lit READ lit WRITE setLit NOTIFY litChanged)
    Q_PROPERTY(QColor ink READ ink WRITE setInk NOTIFY inkChanged)
    Q_PROPERTY(QColor accent READ accent WRITE setAccent NOTIFY accentChanged)
public:
    explicit FingerprintPrint(QQuickItem *parent = nullptr);
    double lit() const { return m_lit; }
    void setLit(double lit);
    QColor ink() const { return m_ink; }
    void setInk(const QColor &ink);
    QColor accent() const { return m_accent; }
    void setAccent(const QColor &accent);

    enum class Size { Full, Small };

    void paint(QPainter *p) override;

Q_SIGNALS:
    void litChanged();
    void inkChanged();
    void accentChanged();

protected:
    void geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry) override;

private:
    double unitScale() const;
    void shapeRidges();
    double lineUnits(double scale) const;

    double m_lit = 0;
    QColor m_ink = Qt::white;
    QColor m_accent = Qt::white;
    int m_rings = 0;
    Size m_size = Size::Full;
    const std::vector<QPainterPath> *m_ridges = nullptr;
};
