#include "wallclock.h"

#include <QCoreApplication>
#include <QJSEngine>
#include <chrono>
#include <ctime>
#include <sys/timerfd.h>
#include <unistd.h>

#include "spring.h"

namespace {

constexpr time_t kSecondsPerMinute = 60;
constexpr time_t kSecondsPerDay = 24 * 60 * kSecondsPerMinute;
constexpr std::chrono::nanoseconds kTickAfterMinuteTurns = std::chrono::milliseconds(30);
constexpr size_t kFormattedMaxBytes = 128;

}

Clock *Clock::create(QQmlEngine *, QJSEngine *)
{
    static Clock *c = new Clock(QCoreApplication::instance());
    QJSEngine::setObjectOwnership(c, QJSEngine::CppOwnership);
    return c;
}

Clock::Clock(QObject *parent) : QObject(parent)
{
    m_fd = timerfd_create(CLOCK_REALTIME, TFD_CLOEXEC | TFD_NONBLOCK);
    if (m_fd >= 0) {
        m_notifier = new QSocketNotifier(m_fd, QSocketNotifier::Read, this);
        connect(m_notifier, &QSocketNotifier::activated, this, &Clock::fired);
    }
    m_minute = std::time(nullptr) / kSecondsPerMinute;
    m_day = localDay();
    armAtNextMinute();
}

qint64 Clock::localDay()
{
    const time_t now = std::time(nullptr);
    tm local;
    localtime_r(&now, &local);
    return (now + local.tm_gmtoff) / kSecondsPerDay;
}

void Clock::armAtNextMinute()
{
    if (m_fd < 0)
        return;
    timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    itimerspec at{};
    at.it_value.tv_sec = (now.tv_sec / kSecondsPerMinute + 1) * kSecondsPerMinute;
    at.it_value.tv_nsec = kTickAfterMinuteTurns.count();
    timerfd_settime(m_fd, TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET, &at, nullptr);
}

void Clock::fired()
{
    uint64_t expirations;
    while (::read(m_fd, &expirations, sizeof expirations) > 0) {
    }
    tzset();
    m_minute = std::time(nullptr) / kSecondsPerMinute;
    Q_EMIT minuteChanged();
    if (const qint64 today = localDay(); today != m_day) {
        m_day = today;
        Q_EMIT dayChanged();
    }
    armAtNextMinute();
}

QString Clock::format(const QString &fmt, qint64) const
{
    const time_t now = std::time(nullptr);
    tm local;
    localtime_r(&now, &local);
    char formatted[kFormattedMaxBytes];
    const size_t length =
        std::strftime(formatted, sizeof formatted, fmt.toUtf8().constData(), &local);
    return QString::fromUtf8(formatted, qsizetype(length));
}

double Clock::monotonic() const
{
    return monotonicNow();
}
