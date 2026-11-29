#include "rowlines.h"

#include <algorithm>
#include <utility>

int RowLines::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_lineCount;
}

QVariant RowLines::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_lineCount)
        return {};
    const int firstRow = index.row() * m_across;
    if (role == FirstRowRole)
        return firstRow;
    if (role != LineRowsRole)
        return {};
    const int endRow = std::min(firstRow + m_across, m_rows->count());
    QVariantList lineRows;
    lineRows.reserve(endRow - firstRow);
    for (int row = firstRow; row < endRow; ++row)
        lineRows.append(m_rows->get(row));
    return lineRows;
}

QHash<int, QByteArray> RowLines::roleNames() const
{
    return {{LineRowsRole, "lineRows"}, {FirstRowRole, "firstRow"}};
}

void RowLines::setRows(RowModel *rows)
{
    if (rows == m_rows)
        return;
    follow(rows);
    Q_EMIT rowsChanged();
}

void RowLines::setAcross(int across)
{
    if (across == m_across)
        return;
    beginResetModel();
    m_across = across;
    m_lineCount = linesFor(sourceCount());
    endResetModel();
    Q_EMIT acrossChanged();
}

void RowLines::follow(RowModel *rows)
{
    beginResetModel();
    for (const QMetaObject::Connection &watch : std::as_const(m_watches))
        disconnect(watch);
    m_watches.clear();
    m_rows = rows;
    if (rows) {
        m_watches = {
            connect(rows, &QAbstractItemModel::rowsInserted, this,
                    [this](const QModelIndex &, int first, int) { rowsShifted(first); }),
            connect(rows, &QAbstractItemModel::rowsRemoved, this,
                    [this](const QModelIndex &, int first, int) { rowsShifted(first); }),
            connect(rows, &QAbstractItemModel::dataChanged, this, &RowLines::rowsEdited),
            connect(rows, &QAbstractItemModel::rowsMoved, this,
                    [this](const QModelIndex &, int start, int end, const QModelIndex &,
                           int destination) { rowsMovedBetween(start, end, destination); }),
            connect(rows, &QAbstractItemModel::modelReset, this, &RowLines::relaid),
            connect(rows, &QObject::destroyed, this,
                    [this] {
                        follow(nullptr);
                        Q_EMIT rowsChanged();
                    }),
        };
    }
    m_lineCount = linesFor(sourceCount());
    endResetModel();
}

void RowLines::rowsShifted(int fromRow)
{
    const int lines = linesFor(sourceCount());
    const int keptLines = std::min(lines, m_lineCount);
    if (lines > m_lineCount) {
        beginInsertRows({}, m_lineCount, lines - 1);
        m_lineCount = lines;
        endInsertRows();
    } else if (lines < m_lineCount) {
        beginRemoveRows({}, lines, m_lineCount - 1);
        m_lineCount = lines;
        endRemoveRows();
    }
    const int firstLine = lineOf(fromRow);
    if (firstLine < keptLines)
        Q_EMIT dataChanged(index(firstLine), index(keptLines - 1), {LineRowsRole});
}

void RowLines::rowsEdited(const QModelIndex &first, const QModelIndex &last)
{
    Q_EMIT dataChanged(index(lineOf(first.row())), index(lineOf(last.row())), {LineRowsRole});
}

void RowLines::rowsMovedBetween(int start, int end, int destination)
{
    const int lowest = std::min(start, destination);
    const int highest = std::max(end, destination - 1);
    Q_EMIT dataChanged(index(lineOf(lowest)), index(lineOf(highest)), {LineRowsRole});
}

void RowLines::relaid()
{
    beginResetModel();
    m_lineCount = linesFor(sourceCount());
    endResetModel();
}

int RowLines::linesFor(int shownRows) const
{
    return (shownRows + m_across - 1) / m_across;
}

int RowLines::sourceCount() const
{
    return m_rows ? m_rows->count() : 0;
}
