#include "ratestries.h"

#include <algorithm>

namespace {

constexpr std::chrono::hours kTryAgainAfter{24};

}

bool RatesTries::allTriedLately(const QList<RatesFile> &files) const
{
    const auto lately = std::chrono::system_clock::now() - kTryAgainAfter;
    return std::ranges::all_of(
        files, [&](const RatesFile &file) { return m_lastTried.value(file.path) > lately; });
}

void RatesTries::markTried(const QList<RatesFile> &files)
{
    const auto now = std::chrono::system_clock::now();
    for (const RatesFile &file : files)
        m_lastTried.insert(file.path, now);
}
