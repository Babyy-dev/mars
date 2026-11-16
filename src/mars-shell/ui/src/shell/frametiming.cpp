#include "frametiming.h"

#include <QGuiApplication>
#include <QHash>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtGui/qpa/qplatformwindow_p.h>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <cstdio>
#include <ctime>
#include <wayland-client.h>

#include "measurementswitches.h"
#include "qwayland-presentation-time.h"
#include "spring.h"

using QWaylandWindowIf = QNativeInterface::Private::QWaylandWindow;
using Timing = MeasurementSwitches::Timing;

namespace {

void report(const QString &name, const char *what, double t, const QStringList &tags = {})
{
    std::fprintf(stderr, "mars-ui: timing %s %s %.6f%s%s\n", qPrintable(name), what, t,
                 tags.isEmpty() ? "" : " ", qPrintable(tags.join(u' ')));
}

class Presentation : public QWaylandClientExtensionTemplate<Presentation>,
                     public QtWayland::wp_presentation
{
public:
    Presentation() : QWaylandClientExtensionTemplate(1) { initialize(); }
    static Presentation *get()
    {
        static Presentation *presentation = new Presentation;
        return presentation;
    }

protected:
    void wp_presentation_clock_id(uint32_t clock) override
    {
        if (clock != CLOCK_MONOTONIC)
            std::fprintf(stderr,
                         "mars-ui: timing: the compositor's clock is %u, not CLOCK_MONOTONIC\n",
                         clock);
    }
};

class Feedback : public QtWayland::wp_presentation_feedback
{
public:
    enum class Frame { FirstOfShow, Later };
    Feedback(struct ::wp_presentation_feedback *feedback, QString name, QStringList tags,
             Frame frame)
        : QtWayland::wp_presentation_feedback(feedback)
        , m_name(std::move(name))
        , m_tags(std::move(tags))
        , m_frame(frame)
    {
    }

protected:
    void wp_presentation_feedback_presented(uint32_t secondsHigh, uint32_t secondsLow,
                                            uint32_t nanoseconds, uint32_t, uint32_t, uint32_t,
                                            uint32_t) override
    {
        const double t = double((quint64(secondsHigh) << 32) | secondsLow) + double(nanoseconds) * 1e-9;
        report(m_name, m_frame == Frame::FirstOfShow ? "present1" : "present", t, m_tags);
        destroyBoth();
    }
    void wp_presentation_feedback_discarded() override
    {
        report(m_name, "discard", monotonicNow(), m_tags);
        destroyBoth();
    }

private:
    void destroyBoth()
    {
        wl_proxy_destroy(reinterpret_cast<wl_proxy *>(object()));
        delete this;
    }
    QString m_name;
    QStringList m_tags;
    Frame m_frame;
};

QHash<QQuickWindow *, FrameTiming *> &probes()
{
    static QHash<QQuickWindow *, FrameTiming *> byWindow;
    return byWindow;
}

}

bool FrameTiming::enabled()
{
    return MeasurementSwitches::get().timing != Timing::Off;
}

bool FrameTiming::everyFrame()
{
    return MeasurementSwitches::get().timing == Timing::EveryFrame;
}

void FrameTiming::attach(QQuickWindow *window, const QString &name)
{
    if (!enabled() || !window)
        return;
    Presentation::get();
    probes().insert(window, new FrameTiming(window, name));
    QObject::connect(window, &QObject::destroyed, [window] { probes().remove(window); });
}

void FrameTiming::mark(QQuickItem *item, const QString &tag)
{
    if (!enabled() || !item || !item->window())
        return;
    FrameTiming *probe = probes().value(item->window());
    if (!probe)
        return;
    {
        QMutexLocker lock(&probe->m_lock);
        probe->m_pending.append(tag);
    }
    item->window()->update();
}

void FrameTiming::reshown(QQuickWindow *window)
{
    FrameTiming *probe = enabled() ? probes().value(window) : nullptr;
    if (!probe)
        return;
    QMutexLocker lock(&probe->m_lock);
    probe->m_firstFramesLeft = kFirstFrames;
}

FrameTiming::FrameTiming(QQuickWindow *window, const QString &name)
    : QObject(window)
    , m_window(window)
    , m_name(name)
{
    connect(window, &QQuickWindow::afterSynchronizing, this, &FrameTiming::synced,
            Qt::DirectConnection);
    connect(window, &QQuickWindow::frameSwapped, this, &FrameTiming::swapped,
            Qt::DirectConnection);
    if (!everyFrame())
        return;
    connect(window, &QQuickWindow::afterAnimating, this, &FrameTiming::animated,
            Qt::DirectConnection);
    connect(
        window, &QQuickWindow::beforeFrameBegin, this, [this] { m_frameBegunAt = monotonicNow(); },
        Qt::DirectConnection);
    connect(
        window, &QQuickWindow::afterRendering, this, [this] { m_renderedAt = monotonicNow(); },
        Qt::DirectConnection);
}

void FrameTiming::animated()
{
    m_animatedAt = monotonicNow();
    m_springMoved = FrameClock::busy(m_window);
}

void FrameTiming::synced()
{
    QStringList tags;
    {
        QMutexLocker lock(&m_lock);
        tags.swap(m_pending);
    }
    const bool firstOfShow = m_firstFramesLeft > 0;
    if (everyFrame()) {
        m_syncedAt = monotonicNow();
        ++m_frame;
        tags.prepend(QStringLiteral("#%1").arg(m_frame)
                     + (m_springMoved ? QStringLiteral(" a") : QString()));
    }
    if (!firstOfShow && tags.isEmpty())
        return;
    auto *presentation = Presentation::get();
    auto *wayland = m_window ? m_window->nativeInterface<QWaylandWindowIf>() : nullptr;
    if (!presentation->isActive() || !wayland || !wayland->surface())
        return;
    if (firstOfShow)
        tags.prepend(QStringLiteral("frame%1").arg(kFirstFrames + 1 - m_firstFramesLeft));
    new Feedback(presentation->feedback(static_cast<wl_surface *>(wayland->surface())), m_name,
                 tags, firstOfShow ? Feedback::Frame::FirstOfShow : Feedback::Frame::Later);
    m_firstSwapPending = m_firstFramesLeft == kFirstFrames;
    if (firstOfShow)
        --m_firstFramesLeft;
}

void FrameTiming::traceFrame()
{
    std::fprintf(stderr, "mars-ui: timing %s frame %llu %d %.6f %.6f %.6f %.6f %.6f\n",
                 qPrintable(m_name), static_cast<unsigned long long>(m_frame), int(m_springMoved),
                 m_animatedAt, m_frameBegunAt, m_syncedAt, m_renderedAt, monotonicNow());
    m_springMoved = false;
}

void FrameTiming::swapped()
{
    if (everyFrame())
        traceFrame();
    if (m_firstSwapPending) {
        m_firstSwapPending = false;
        report(m_name, "swap1", monotonicNow());
    }
}
