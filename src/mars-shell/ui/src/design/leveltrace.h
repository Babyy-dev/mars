#pragma once

#include <QColor>
#include <QList>
#include <QPointF>
#include <QQuickPaintedItem>
#include <QtQml/qqmlregistration.h>

class LevelTrace : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QList<double> levels MEMBER m_levels NOTIFY changed)
    Q_PROPERTY(int span MEMBER m_span NOTIFY changed)
    Q_PROPERTY(QColor color MEMBER m_color NOTIFY changed)
    Q_PROPERTY(QColor fill MEMBER m_fill NOTIFY changed)
    Q_PROPERTY(QColor guide MEMBER m_guide NOTIFY changed)
    Q_PROPERTY(QColor floor MEMBER m_floor NOTIFY changed)
    Q_PROPERTY(double line MEMBER m_line NOTIFY changed)
    Q_PROPERTY(double pointerX MEMBER m_pointerX NOTIFY pointerXChanged)
    Q_PROPERTY(int pointedIndex READ pointedIndex NOTIFY pointedChanged)
    Q_PROPERTY(QPointF pointedAt READ pointedAt NOTIFY pointedChanged)
public:
    explicit LevelTrace(QQuickItem *parent = nullptr);
    void paint(QPainter *p) override;

    int pointedIndex() const { return m_pointedIndex; }
    QPointF pointedAt() const { return m_pointedAt; }

Q_SIGNALS:
    void changed();
    void pointerXChanged();
    void pointedChanged();

private:
    double sampleGap() const;
    QPointF sampleAt(qsizetype index) const;
    int indexNearest(double x) const;
    void point();
    void paintGuides(QPainter *p) const;
    void paintCurve(QPainter *p) const;

    QList<double> m_levels;
    int m_span = 60;
    QColor m_color = Qt::white;
    QColor m_fill = Qt::transparent;
    QColor m_guide = Qt::transparent;
    QColor m_floor = Qt::transparent;
    double m_line = 1.5;
    double m_pointerX = -1;
    int m_pointedIndex = -1;
    QPointF m_pointedAt;
};
