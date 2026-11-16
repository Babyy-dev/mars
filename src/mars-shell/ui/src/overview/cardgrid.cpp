#include "cardgrid.h"

#include <algorithm>

namespace {

constexpr qreal kWiderBy = 0.5;

int rowsFor(int count, int columns) { return (count + columns - 1) / columns; }

}

template <typename T> void CardGrid::set(T &member, const T &value)
{
    if (member == value)
        return;
    member = value;
    layOut();
    Q_EMIT changed();
}

void CardGrid::setCount(int count) { set(m_count, count); }
void CardGrid::setWidth(qreal width) { set(m_width, width); }
void CardGrid::setHeight(qreal height) { set(m_height, height); }
void CardGrid::setAspect(qreal aspect) { set(m_aspect, aspect); }
void CardGrid::setPad(qreal pad) { set(m_pad, pad); }
void CardGrid::setGap(qreal gap) { set(m_gap, gap); }
void CardGrid::setLabelHeight(qreal height) { set(m_labelHeight, height); }

qreal CardGrid::cardWidth(int columns) const
{
    const int rows = rowsFor(m_count, columns);
    const qreal byWidth = (m_width - 2 * m_pad - (columns - 1) * m_gap) / columns;
    const qreal byHeight =
        (m_height - 2 * m_pad - rows * m_labelHeight - (rows - 1) * m_gap) / rows * m_aspect;
    return std::min(byWidth, byHeight);
}

void CardGrid::layOut()
{
    m_rects.clear();
    if (m_count <= 0 || m_width <= 0 || m_height <= 0 || m_aspect <= 0) {
        Q_EMIT laidOut();
        return;
    }
    int columns = 1;
    qreal width = cardWidth(1);
    for (int tried = 2; tried <= m_count; ++tried)
        if (const qreal w = cardWidth(tried); w > width + kWiderBy) {
            width = w;
            columns = tried;
        }
    const int rows = rowsFor(m_count, columns);
    const qreal height = width / m_aspect;
    const qreal top =
        (m_height - (rows * (height + m_labelHeight) + (rows - 1) * m_gap)) / 2;
    for (int i = 0; i < m_count; ++i) {
        const int row = i / columns;
        const int column = i % columns;
        const int inRow = std::min(columns, m_count - row * columns);
        const qreal left = (m_width - (inRow * width + (inRow - 1) * m_gap)) / 2;
        m_rects.append(QRectF(left + column * (width + m_gap),
                              top + row * (height + m_labelHeight + m_gap), width, height));
    }
    m_columns = columns;
    Q_EMIT laidOut();
}
