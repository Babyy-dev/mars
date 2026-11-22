#include "columnfit.h"

#include <QFontMetricsF>
#include <algorithm>

double ColumnFit::fit(RowModel *rows) const
{
    if (!rows)
        return clamped(0);
    const QFontMetricsF metrics(m_font);
    const QString name = QStringLiteral("name");
    double longest = 0;
    for (int i = 0; i < rows->count(); ++i)
        longest = std::max(longest,
                           metrics.horizontalAdvance(
                               rows->data(rows->index(i), RowModel::RowRole).toMap().value(name).toString()));
    return columns::fit(longest, limits());
}

double ColumnFit::clamped(double wanted) const
{
    return columns::clamped(wanted, limits());
}
