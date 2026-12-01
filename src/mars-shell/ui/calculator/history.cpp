#include "history.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSaveFile>
#include <QStandardPaths>
#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

QString defaultFile()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericStateLocation) +
           u"/mars/calculator/history.jsonl"_s;
}

struct ReadHistory
{
    QList<HistoryLine> newestFirst;
    qsizetype linesOnDisk = 0;
};

ReadHistory readHistory(const QString &file)
{
    QFile saved(file);
    if (!saved.open(QIODevice::ReadOnly))
        return {};
    ReadHistory read;
    while (!saved.atEnd()) {
        const QByteArray text = saved.readLine().trimmed();
        if (text.isEmpty())
            continue;
        ++read.linesOnDisk;
        if (const std::optional<HistoryLine> line = readLine(text))
            read.newestFirst.append(*line);
    }
    std::ranges::reverse(read.newestFirst);
    return read;
}

bool append(const QString &file, const QByteArray &line)
{
    QDir().mkpath(QFileInfo(file).path());
    QFile saved(file);
    return saved.open(QIODevice::Append) && saved.write(line) == line.size();
}

bool rewrite(const QString &file, const QByteArray &lines)
{
    QDir().mkpath(QFileInfo(file).path());
    QSaveFile saved(file);
    return saved.open(QIODevice::WriteOnly) && saved.write(lines) == lines.size() && saved.commit();
}

}

History::History(QObject *parent)
    : History(defaultFile(), parent)
{
}

History::History(const QString &file, QObject *parent)
    : QAbstractListModel(parent)
    , m_file(file)
    , m_today(QDate::currentDate())
{
    m_disk.setMaxThreadCount(1);
    load();
}

History::~History()
{
    m_disk.waitForDone();
}

int History::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_lines.size());
}

QVariant History::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const HistoryLine &line = m_lines.at(index.row());
    switch (role) {
    case ExpressionRole:
        return line.expression;
    case ResultRole:
        return line.result;
    case ExactRole:
        return line.exact;
    case DayRole:
        return dayName(dayOf(index.row()), m_today);
    case StartsDayRole:
        return index.row() == 0 || dayOf(index.row() - 1) != dayOf(index.row());
    }
    return {};
}

QHash<int, QByteArray> History::roleNames() const
{
    return {{ExpressionRole, "expression"},
            {ResultRole, "result"},
            {ExactRole, "exact"},
            {DayRole, "day"},
            {StartsDayRole, "startsDay"}};
}

void History::record(const Answer &answer)
{
    if (!answer.error.isEmpty() || answer.result.isEmpty())
        return;
    const HistoryLine line{.time = QDateTime::currentDateTime(),
                           .expression = answer.expression,
                           .result = answer.result,
                           .exact = answer.exact};
    const qsizetype before = m_lines.size();
    followToday();
    Q_EMIT recorded();
    beginInsertRows({}, 0, 0);
    m_lines.prepend(line);
    endInsertRows();
    if (before > 0)
        Q_EMIT dataChanged(index(1), index(1), {StartsDayRole});
    keepWithinCap();
    if (m_lines.size() != before)
        Q_EMIT countChanged();
    const QString file = m_file;
    const QByteArray saved = savedLine(line);
    m_disk.start([file, saved] {
        if (!append(file, saved))
            qWarning("calculator: a history line could not be saved to %s", qPrintable(file));
    });
    ++m_linesOnDisk;
    rewriteIfLong();
}

void History::pick(int row, bool expression)
{
    if (row < 0 || row >= m_lines.size())
        return;
    const HistoryLine &line = m_lines.at(row);
    Q_EMIT insertAsked(expression ? expressionInsertion(line) : resultInsertion(line));
}

void History::clear()
{
    ++m_generation;
    m_linesOnDisk = 0;
    if (!m_lines.isEmpty()) {
        beginResetModel();
        m_lines.clear();
        endResetModel();
        Q_EMIT countChanged();
    }
    const QString file = m_file;
    m_disk.start([file] {
        if (QFile::exists(file) && !QFile::remove(file))
            qWarning("calculator: history could not be cleared at %s", qPrintable(file));
    });
}

void History::load()
{
    const QString file = m_file;
    const quint64 generation = m_generation;
    m_disk.start([this, file, generation] {
        ReadHistory read = readHistory(file);
        QMetaObject::invokeMethod(this, [this, read = std::move(read), generation] {
            receive(read.newestFirst, read.linesOnDisk, generation);
        });
    });
}

void History::receive(const QList<HistoryLine> &newestFirst, qsizetype linesOnDisk,
                      quint64 generation)
{
    if (generation == m_generation && !newestFirst.isEmpty()) {
        const int first = int(m_lines.size());
        beginInsertRows({}, first, first + int(newestFirst.size()) - 1);
        m_lines.append(newestFirst);
        endInsertRows();
        if (first > 0)
            Q_EMIT dataChanged(index(first), index(first), {StartsDayRole});
        keepWithinCap();
        if (m_lines.size() != first)
            Q_EMIT countChanged();
        m_linesOnDisk += linesOnDisk;
        rewriteIfLong();
    }
    Q_EMIT loaded();
}

void History::keepWithinCap()
{
    if (m_lines.size() <= kKeptLines)
        return;
    beginRemoveRows({}, int(kKeptLines), int(m_lines.size()) - 1);
    m_lines.resize(kKeptLines);
    endRemoveRows();
}

void History::rewriteIfLong()
{
    if (m_linesOnDisk <= kKeptLines + kRewriteAfterExtra)
        return;
    QByteArray saved;
    for (auto line = m_lines.crbegin(); line != m_lines.crend(); ++line)
        saved += savedLine(*line);
    m_linesOnDisk = m_lines.size();
    const QString file = m_file;
    m_disk.start([file, saved] {
        if (!rewrite(file, saved))
            qWarning("calculator: history could not be shortened at %s", qPrintable(file));
    });
}

void History::followToday()
{
    const QDate today = QDate::currentDate();
    if (today == m_today)
        return;
    m_today = today;
    if (!m_lines.isEmpty())
        Q_EMIT dataChanged(index(0), index(int(m_lines.size()) - 1), {DayRole});
}

QDate History::dayOf(int row) const
{
    return m_lines.at(row).time.date();
}
