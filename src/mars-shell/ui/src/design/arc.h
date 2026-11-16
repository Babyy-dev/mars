#pragma once

#include <QColor>
#include <QQuickPaintedItem>
#include <QtQml/qqmlregistration.h>

class Arc : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QColor color MEMBER m_color NOTIFY changed)
    Q_PROPERTY(double line MEMBER m_line NOTIFY changed)
    Q_PROPERTY(double sweep MEMBER m_sweep NOTIFY changed)
public:
    explicit Arc(QQuickItem *parent = nullptr);
    void paint(QPainter *p) override;

Q_SIGNALS:
    void changed();

private:
    QColor m_color = Qt::white;
    double m_line = 1.75, m_sweep = 0.75;
};
