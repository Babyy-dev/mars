#include "exchangerates.h"

#include <QDateTime>
#include <QHash>
#include <algorithm>
#include <chrono>
#include <libqalculate/qalculate.h>

using namespace Qt::StringLiterals;

namespace {

constexpr int kEcbSource = 1;
constexpr int kCoinbaseSource = 2;
constexpr int kCurrencyListSource = 3;
constexpr int kNbrbSource = 4;
constexpr int kSeparateSources = kNbrbSource;
constexpr std::chrono::hours kRatesFreshFor{25};

const QHash<int, QList<QByteArrayList>> kSingleSiteMarks = {
    {kEcbSource, {{"Cube"_ba}}},
    {kCoinbaseSource, {{"\"amount\":"_ba}, {"\"currency\":"_ba}}},
    {kNbrbSource, {{"\"Cur_OfficialRate\":"_ba}}}};

const QList<QByteArrayList> kEuroListMarks = {
    {": {"_ba, ":{"_ba}, {"\"eur\": 1,"_ba, "\"eur\":1,"_ba, "\"EUR\": 1,"_ba, "\"EUR\":1,"_ba}};

const QList<RatesSite> kCurrencyListSites = {
    {.url = QUrl(
         u"https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/eur.json"_s),
     .marks = kEuroListMarks},
    {.url = QUrl(u"https://latest.currency-api.pages.dev/v1/currencies/eur.json"_s),
     .marks = kEuroListMarks},
    {.url = QUrl(u"https://www.mycurrency.net/FR.json"_s),
     .marks = {{"\"currency_code\":"_ba}, {"\"baseCurrency\":\"EUR\""_ba}}},
    {.url = QUrl(u"https://www.floatrates.com/daily/eur.json"_s),
     .marks = {{"\"alphaCode\":"_ba}}}};

int separateSources(int sourcesUsed)
{
    return std::min(sourcesUsed, kSeparateSources);
}

time_t oldestRatesTime(Calculator &calculator, int sourcesUsed)
{
    time_t oldest = calculator.getExchangeRatesTime(kEcbSource);
    for (int source = kEcbSource + 1; source <= separateSources(sourcesUsed); ++source)
        oldest = std::min(oldest, calculator.getExchangeRatesTime(source));
    return oldest;
}

QList<RatesSite> sitesOf(Calculator &calculator, int source)
{
    if (source == kCurrencyListSource)
        return kCurrencyListSites;
    return {{.url = QUrl(QString::fromStdString(calculator.getExchangeRatesUrl(source))),
             .marks = kSingleSiteMarks.value(source)}};
}

}

QDate ratesDate(Calculator &calculator, int sourcesUsed)
{
    if (sourcesUsed <= 0)
        return {};
    return QDateTime::fromSecsSinceEpoch(qint64(oldestRatesTime(calculator, sourcesUsed))).date();
}

bool ratesStale(Calculator &calculator, int sourcesUsed)
{
    if (sourcesUsed <= 0)
        return false;
    const auto rates =
        std::chrono::system_clock::from_time_t(oldestRatesTime(calculator, sourcesUsed));
    return std::chrono::system_clock::now() - rates >= kRatesFreshFor;
}

QList<RatesFile> ratesFiles(Calculator &calculator, int sourcesUsed)
{
    QList<RatesFile> files;
    for (int source = kEcbSource; source <= separateSources(sourcesUsed); ++source)
        files.append({.path = QString::fromStdString(calculator.getExchangeRatesFileName(source)),
                      .sites = sitesOf(calculator, source),
                      .datedByServer = source == kEcbSource});
    return files;
}
