#pragma once

#include <QHash>
#include <QList>
#include <QString>
#include <chrono>

#include "ratesfile.h"

class RatesTries
{
public:
    bool allTriedLately(const QList<RatesFile> &files) const;
    void markTried(const QList<RatesFile> &files);

private:
    QHash<QString, std::chrono::system_clock::time_point> m_lastTried;
};
