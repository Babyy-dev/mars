#include "rowchoice.h"

#include <algorithm>

namespace {

const QString kPath = QStringLiteral("path");
const QString kName = QStringLiteral("name");

}

RowChoice::RowChoice(QObject *parent) : QObject(parent)
{
    m_typed.setSingleShot(true);
    connect(&m_typed, &QTimer::timeout, this, [this] { m_typedText.clear(); });
}

void RowChoice::setRows(RowModel *rows)
{
    if (rows == m_rows)
        return;
    for (const QMetaObject::Connection &watch : std::as_const(m_watches))
        disconnect(watch);
    m_watches.clear();
    m_rows = rows;
    if (rows) {
        const auto refresh = [this] { refreshRows(); };
        m_watches = {
            connect(rows, &QAbstractItemModel::rowsInserted, this, refresh),
            connect(rows, &QAbstractItemModel::rowsRemoved, this, refresh),
            connect(rows, &QAbstractItemModel::dataChanged, this, refresh),
            connect(rows, &QAbstractItemModel::modelReset, this, refresh),
        };
    }
    Q_EMIT rowsChanged();
    refreshRows();
}

void RowChoice::setCount(int count)
{
    if (count == m_count)
        return;
    m_count = count;
    Q_EMIT countChanged();
}

void RowChoice::setMultiple(bool multiple)
{
    if (multiple == m_multiple)
        return;
    m_multiple = multiple;
    Q_EMIT multipleChanged();
}

void RowChoice::setKeyedByPath(bool byPath)
{
    if (byPath == m_keyedByPath)
        return;
    m_keyedByPath = byPath;
    Q_EMIT keyedByPathChanged();
    refreshRows();
}

void RowChoice::setTypeAheadMs(int ms)
{
    if (ms == m_typed.interval())
        return;
    m_typed.setInterval(ms);
    Q_EMIT typeAheadMsChanged();
}

void RowChoice::setChosen(const QStringList &chosen)
{
    if (chosen == m_chosen)
        return;
    m_chosen = chosen;
    m_chosenSet = QSet<QString>(chosen.cbegin(), chosen.cend());
    for (auto it = m_outside.begin(); it != m_outside.end();)
        it = has(it.key()) ? std::next(it) : m_outside.erase(it);
    Q_EMIT chosenChanged();
    refreshRows();
}

void RowChoice::setCursor(int cursor)
{
    if (cursor == m_cursor)
        return;
    m_cursor = cursor;
    Q_EMIT cursorChanged();
}

QString RowChoice::idOf(const QString &path) const
{
    return m_keyedByPath ? path : path.sliced(path.lastIndexOf(u'/') + 1);
}

QVariantMap RowChoice::rowAt(int index) const
{
    return m_rows && index >= 0 && index < m_count ? m_rows->get(index) : QVariantMap();
}

QString RowChoice::pathAt(int index) const
{
    return rowAt(index).value(kPath).toString();
}

void RowChoice::choose(int index, int modifiers)
{
    const QString path = pathAt(index);
    if (path.isEmpty())
        return;
    if (m_multiple && (modifiers & Qt::ShiftModifier) && m_anchor >= 0)
        setChosen(range(m_anchor, index));
    else if (m_multiple && (modifiers & Qt::ControlModifier))
        setChosen(flipped(path));
    else
        setChosen({path});
    if (!(modifiers & Qt::ShiftModifier))
        m_anchor = index;
    setCursor(index);
}

QStringList RowChoice::flipped(const QString &path) const
{
    QStringList out = m_chosen;
    if (out.removeAll(path) == 0)
        out.append(path);
    return out;
}

void RowChoice::toggle(int index)
{
    choose(index, m_multiple ? Qt::ControlModifier : Qt::NoModifier);
}

int RowChoice::step(int by, int modifiers)
{
    if (m_count == 0)
        return -1;
    const int next = std::clamp(m_cursor + by, 0, m_count - 1);
    choose(next, modifiers & Qt::ShiftModifier);
    return next;
}

int RowChoice::typeAhead(const QString &letter)
{
    m_typedText += letter.toLower();
    m_typed.start();
    for (int at = 0; at < m_count; ++at) {
        if (rowAt(at).value(kName).toString().toLower().startsWith(m_typedText)) {
            choose(at, Qt::NoModifier);
            return at;
        }
    }
    return -1;
}

QStringList RowChoice::range(int from, int to) const
{
    QStringList paths;
    for (int at = std::min(from, to); at <= std::max(from, to); ++at)
        if (const QString path = pathAt(at); !path.isEmpty())
            paths.append(path);
    return paths;
}

void RowChoice::chooseAll()
{
    if (m_multiple)
        setChosen(range(0, m_count - 1));
}

void RowChoice::chooseRow(const QVariantMap &row)
{
    const QString path = row.value(kPath).toString();
    if (path.isEmpty())
        return;
    m_outside.insert(path, row);
    setChosen({path});
    setCursor(m_rows ? m_rows->indexOf(idOf(path)) : -1);
}

void RowChoice::clear()
{
    setChosen({});
    setCursor(-1);
    m_anchor = -1;
}

void RowChoice::refreshRows()
{
    QVariantList rows;
    for (const QString &path : std::as_const(m_chosen)) {
        const int index = m_rows ? m_rows->indexOf(idOf(path)) : -1;
        const QVariantMap row = index >= 0 ? m_rows->get(index) : m_outside.value(path);
        if (row.contains(kPath))
            rows.append(row);
    }
    if (rows == m_chosenRows)
        return;
    m_chosenRows = rows;
    Q_EMIT chosenRowsChanged();
}
