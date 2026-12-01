#pragma once

#include <QByteArray>
#include <QByteArrayView>
#include <QDate>
#include <QDateTime>
#include <QString>
#include <optional>

struct HistoryLine
{
    QDateTime time;
    QString expression;
    QString result;
    QString exact;

    friend bool operator==(const HistoryLine &, const HistoryLine &) = default;
};

QByteArray savedLine(const HistoryLine &line);
std::optional<HistoryLine> readLine(QByteArrayView saved);
QString resultInsertion(const HistoryLine &line);
QString expressionInsertion(const HistoryLine &line);
QString dayName(const QDate &day, const QDate &today);
