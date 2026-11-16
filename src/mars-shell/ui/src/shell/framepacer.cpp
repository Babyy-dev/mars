#include "framepacer.h"

#include <QCoreApplication>
#include <QEvent>
#include <QHash>
#include <QQuickWindow>
#include <QScreen>
#include <chrono>

#include "measurementswitches.h"

using std::chrono::milliseconds;
using Pacing = MeasurementSwitches::Pacing;

namespace {

constexpr milliseconds kFrameInFlightGiveUp{100};
constexpr milliseconds kOthersSyncingWithin{50};
constexpr double kFallbackRefreshHz = 60.0;
constexpr double kFramesFollowWithinRefreshes = 1.5;

QMutex lastSyncLock;
QHash<const QQuickWindow *, qint64> lastSyncMs;

QElapsedTimer &syncClock()
{
    static QElapsedTimer clock = [] {
        QElapsedTimer started;
        started.start();
        return started;
    }();
    return clock;
}

bool othersSyncing(const QQuickWindow *self)
{
    if (!MeasurementSwitches::get().pacingStepsBack)
        return false;
    const qint64 now = syncClock().elapsed();
    QMutexLocker lock(&lastSyncLock);
    for (auto it = lastSyncMs.cbegin(); it != lastSyncMs.cend(); ++it)
        if (it.key() != self && now - it.value() < kOthersSyncingWithin.count())
            return true;
    return false;
}

}

void FramePacer::attachIf(QQuickWindow *window, Latency latency)
{
    const Pacing pacing = MeasurementSwitches::get().pacing;
    if (!window || pacing == Pacing::Qt)
        return;
    const bool holds = pacing == Pacing::All || latency == Latency::Low;
    new FramePacer(window, holds ? Holds::UpdateRequests : Holds::Nothing);
}

FramePacer::FramePacer(QQuickWindow *window, Holds holds)
    : QObject(window)
    , m_window(window)
{
    reportSyncs();
    if (holds == Holds::UpdateRequests)
        holdUpdateRequests();
}

void FramePacer::reportSyncs()
{
    QQuickWindow *window = m_window;
    connect(
        window, &QQuickWindow::afterSynchronizing, this,
        [window] {
            QMutexLocker lock(&lastSyncLock);
            lastSyncMs.insert(window, syncClock().elapsed());
        },
        Qt::DirectConnection);
    connect(window, &QObject::destroyed, [window] {
        QMutexLocker lock(&lastSyncLock);
        lastSyncMs.remove(window);
    });
}

void FramePacer::holdUpdateRequests()
{
    connect(m_window, &QQuickWindow::afterSynchronizing, this, &FramePacer::frameSynced,
            Qt::DirectConnection);
    connect(m_window, &QQuickWindow::afterFrameEnd, this, &FramePacer::frameEnded,
            Qt::DirectConnection);
    m_window->installEventFilter(this);
    m_lateRelease.setSingleShot(true);
    m_lateRelease.setTimerType(Qt::PreciseTimer);
    connect(&m_lateRelease, &QTimer::timeout, this, &FramePacer::releaseLate);
    m_giveUp.setSingleShot(true);
    connect(&m_giveUp, &QTimer::timeout, this, &FramePacer::askAgainIfNeverEnded);
}

void FramePacer::askAgainIfNeverEnded()
{
    {
        QMutexLocker lock(&m_lock);
        if (!m_held)
            return;
        m_held = false;
        m_inFlight = false;
    }
    m_window->requestUpdate();
}

void FramePacer::releaseLate()
{
    m_releasing = true;
    QEvent updateRequest(QEvent::UpdateRequest);
    QCoreApplication::sendEvent(m_window, &updateRequest);
    m_releasing = false;
}

void FramePacer::frameSynced()
{
    QMutexLocker lock(&m_lock);
    m_inFlight = true;
    m_inFlightFor.start();
}

void FramePacer::frameEnded()
{
    bool askAgain;
    {
        QMutexLocker lock(&m_lock);
        m_inFlight = false;
        askAgain = std::exchange(m_held, false);
    }
    QMetaObject::invokeMethod(
        this,
        [this, askAgain] {
            m_sinceFrameEnded.start();
            if (askAgain)
                m_window->requestUpdate();
        },
        Qt::QueuedConnection);
}

bool FramePacer::eventFilter(QObject *watched, QEvent *event)
{
    if (watched != m_window || event->type() != QEvent::UpdateRequest || othersSyncing(m_window))
        return QObject::eventFilter(watched, event);
    if (holdForFrameInFlight())
        return true;
    if (MeasurementSwitches::get().pacing == Pacing::Late && !m_releasing && holdUntilLate())
        return true;
    return QObject::eventFilter(watched, event);
}

bool FramePacer::holdForFrameInFlight()
{
    QMutexLocker lock(&m_lock);
    if (!m_inFlight || m_inFlightFor.elapsed() >= kFrameInFlightGiveUp.count())
        return false;
    m_held = true;
    lock.unlock();
    m_giveUp.start(kFrameInFlightGiveUp);
    return true;
}

double FramePacer::refreshMs() const
{
    const double hz = m_window->screen() ? m_window->screen()->refreshRate() : kFallbackRefreshHz;
    return 1000.0 / (hz > 1 ? hz : kFallbackRefreshHz);
}

bool FramePacer::holdUntilLate()
{
    if (m_lateRelease.isActive())
        return true;
    const double refresh = refreshMs();
    const bool framesFollow = m_sinceFrameEnded.isValid()
        && m_sinceFrameEnded.elapsed() < refresh * kFramesFollowWithinRefreshes;
    if (!framesFollow)
        return false;
    const auto margin = double(MeasurementSwitches::get().lateSyncMargin.count());
    const int waitMs = int(refresh - margin - 0.5);
    if (waitMs <= 0)
        return false;
    m_lateRelease.start(waitMs);
    return true;
}
