#include "ratesdownload.h"

#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QSaveFile>
#include <algorithm>
#include <chrono>

namespace {

constexpr std::chrono::seconds kRatesFetchTimeout{5};
constexpr qint64 kMostRatesBytes = 1'000'000;

bool carriesRates(const RatesSite &site, const QByteArray &body)
{
    return std::ranges::all_of(site.marks, [&](const QByteArrayList &marks) {
        return std::ranges::any_of(marks,
                                   [&](const QByteArray &mark) { return body.contains(mark); });
    });
}

bool savedAs(const QString &path, const QByteArray &body, const QDateTime &modified)
{
    if (!QDir().mkpath(QFileInfo(path).absolutePath()))
        return false;
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly) || file.write(body) != body.size() || !file.flush())
        return false;
    if (modified.isValid() && !file.setFileTime(modified, QFileDevice::FileModificationTime))
        return false;
    return file.commit();
}

}

RatesDownload::RatesDownload(QList<RatesFile> files)
    : m_files(std::move(files))
{
    m_network.setAutoDeleteReplies(true);
    m_network.setTransferTimeout(kRatesFetchTimeout);
    connect(&m_network, &QNetworkAccessManager::finished, this, &RatesDownload::receive);
}

void RatesDownload::start()
{
    if (m_files.isEmpty()) {
        Q_EMIT finished(false);
        return;
    }
    for (qsizetype file = 0; file < m_files.size(); ++file)
        ask({.file = file});
}

void RatesDownload::ask(Attempt attempt)
{
    const RatesSite &site = m_files[attempt.file].sites[attempt.site];
    QNetworkReply *reply = m_network.get(QNetworkRequest(site.url));
    m_attempts.insert(reply, attempt);
    connect(reply, &QNetworkReply::downloadProgress, reply, [reply](qint64 received, qint64 total) {
        if (std::max(received, total) > kMostRatesBytes)
            reply->abort();
    });
}

void RatesDownload::receive(QNetworkReply *reply)
{
    const Attempt attempt = m_attempts.take(reply);
    if (written(reply, attempt))
        m_saved = true;
    else if (attempt.site + 1 < m_files[attempt.file].sites.size())
        ask({.file = attempt.file, .site = attempt.site + 1});
    if (m_attempts.isEmpty())
        Q_EMIT finished(m_saved);
}

bool RatesDownload::written(QNetworkReply *reply, Attempt attempt) const
{
    if (reply->error() != QNetworkReply::NoError)
        return false;
    const RatesFile &file = m_files[attempt.file];
    const QByteArray body = reply->readAll();
    if (!carriesRates(file.sites[attempt.site], body))
        return false;
    const QDateTime modified = file.datedByServer
                                   ? reply->header(QNetworkRequest::LastModifiedHeader).toDateTime()
                                   : QDateTime();
    return savedAs(file.path, body, modified);
}
