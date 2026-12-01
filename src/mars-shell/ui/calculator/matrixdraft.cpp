#include "matrixdraft.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

const QString kEmptyCellValue = u"0"_s;

QString bracketed(const QString &cell)
{
    const QString value = cell.trimmed();
    return u"("_s + (value.isEmpty() ? kEmptyCellValue : value) + u")"_s;
}

}

QStringList MatrixDraft::cells() const
{
    QStringList flat;
    for (const QStringList &line : m_grid)
        flat << line;
    return flat;
}

QString MatrixDraft::expression() const
{
    const int rowsKept = filledRows();
    const int columnsKept = filledColumns();
    if (rowsKept == 0)
        return {};
    QStringList lines;
    for (int row = 0; row < rowsKept; ++row) {
        QStringList entries;
        for (int column = 0; column < columnsKept; ++column)
            entries << bracketed(m_grid[row][column]);
        lines << u"["_s + entries.join(u", "_s) + u"]"_s;
    }
    return u"["_s + lines.join(u", "_s) + u"]"_s;
}

void MatrixDraft::clear()
{
    reset(1, 1, {});
}

void MatrixDraft::reset(int rowCount, int columnCount, const QStringList &values)
{
    const int rowsShown = std::clamp(rowCount, 1, kLargestSide);
    const int columnsShown = std::clamp(columnCount, 1, kLargestSide);
    QList<QStringList> grid;
    for (int row = 0; row < rowsShown; ++row) {
        QStringList line;
        for (int column = 0; column < columnsShown; ++column)
            line << values.value(row * columnCount + column);
        grid << line;
    }
    const bool reshaped = rowsShown != rows() || columnsShown != columns();
    const bool refilled = grid != m_grid;
    m_grid = grid;
    if (reshaped)
        Q_EMIT shapeChanged();
    if (refilled)
        Q_EMIT cellsChanged();
    setCursor(0, 0);
}

void MatrixDraft::write(int index, const QString &text)
{
    QString &cell = m_grid[index / columns()][index % columns()];
    if (cell == text)
        return;
    cell = text;
    Q_EMIT cellsChanged();
}

void MatrixDraft::place(int index)
{
    setCursor(index / columns(), index % columns());
}

void MatrixDraft::tab()
{
    if (m_column + 1 < columns())
        return setCursor(m_row, m_column + 1);
    if (m_row == 0 && columns() < kLargestSide) {
        addColumn();
        return setCursor(m_row, m_column + 1);
    }
    if (m_row + 1 < rows())
        return setCursor(m_row + 1, 0);
    if (rows() < kLargestSide) {
        addRow();
        return setCursor(m_row + 1, 0);
    }
    setCursor(0, 0);
}

void MatrixDraft::backtab()
{
    if (m_column > 0)
        return setCursor(m_row, m_column - 1);
    if (m_row > 0)
        return setCursor(m_row - 1, columns() - 1);
    setCursor(rows() - 1, columns() - 1);
}

void MatrixDraft::enter()
{
    if (m_row + 1 < rows())
        return setCursor(m_row + 1, 0);
    if ((rows() > 1 && rowIsEmpty(m_row)) || rows() == kLargestSide) {
        Q_EMIT finished();
        return;
    }
    addRow();
    setCursor(m_row + 1, 0);
}

void MatrixDraft::move(int rowStep, int columnStep)
{
    setCursor(std::clamp(m_row + rowStep, 0, rows() - 1),
              std::clamp(m_column + columnStep, 0, columns() - 1));
}

bool MatrixDraft::typed(int key, int modifiers, bool caretAtStart, bool caretAtEnd)
{
    switch (key) {
    case Qt::Key_Tab:
        tab();
        return true;
    case Qt::Key_Backtab:
        backtab();
        return true;
    case Qt::Key_Return:
    case Qt::Key_Enter:
        if (modifiers & Qt::ControlModifier)
            Q_EMIT finished();
        else
            enter();
        return true;
    case Qt::Key_Up:
        move(-1, 0);
        return true;
    case Qt::Key_Down:
        move(1, 0);
        return true;
    case Qt::Key_Left:
        if (caretAtStart)
            move(0, -1);
        return caretAtStart;
    case Qt::Key_Right:
        if (caretAtEnd)
            move(0, 1);
        return caretAtEnd;
    default:
        return false;
    }
}

void MatrixDraft::setCursor(int row, int column)
{
    if (row == m_row && column == m_column)
        return;
    m_row = row;
    m_column = column;
    Q_EMIT cursorChanged();
}

void MatrixDraft::addRow()
{
    m_grid << QStringList(columns());
    Q_EMIT shapeChanged();
    Q_EMIT cellsChanged();
}

void MatrixDraft::addColumn()
{
    for (QStringList &line : m_grid)
        line << QString();
    Q_EMIT shapeChanged();
    Q_EMIT cellsChanged();
}

bool MatrixDraft::rowIsEmpty(int row) const
{
    return std::ranges::all_of(m_grid[row],
                               [](const QString &cell) { return cell.trimmed().isEmpty(); });
}

int MatrixDraft::filledRows() const
{
    for (int row = rows() - 1; row >= 0; --row)
        if (!rowIsEmpty(row))
            return row + 1;
    return 0;
}

int MatrixDraft::filledColumns() const
{
    int filled = 0;
    for (const QStringList &line : m_grid)
        for (int column = 0; column < columns(); ++column)
            if (!line[column].trimmed().isEmpty())
                filled = std::max(filled, column + 1);
    return filled;
}
