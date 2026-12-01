#include "roundedboxborder.h"

RoundedBoxBorder::RoundedBoxBorder(QObject *parent) : QObject(parent) {}

void RoundedBoxBorder::setWidth(qreal width)
{
    if (width == m_width)
        return;
    m_width = width;
    Q_EMIT widthChanged();
}

void RoundedBoxBorder::setColor(const QColor &color)
{
    if (color == m_color)
        return;
    m_color = color;
    Q_EMIT colorChanged();
}
