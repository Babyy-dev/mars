#pragma once

#include <QColor>
#include <QObject>
#include <QtQml/qqmlregistration.h>

class RoundedBoxBorder : public QObject
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(qreal width READ width WRITE setWidth NOTIFY widthChanged)
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
public:
    explicit RoundedBoxBorder(QObject *parent);

    qreal width() const { return m_width; }
    void setWidth(qreal width);
    QColor color() const { return m_color; }
    void setColor(const QColor &color);
    qreal drawnWidth() const { return m_color.alpha() > 0 ? m_width : 0; }

Q_SIGNALS:
    void widthChanged();
    void colorChanged();

private:
    qreal m_width = 1;
    QColor m_color = Qt::transparent;
};
