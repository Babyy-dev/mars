#include "zoom.h"

#include <QQuickWindow>
#include <cmath>

namespace {

constexpr double kMillisecondsPerSecond = 1000.0;

double easeOutQuart(double t) { return 1 - std::pow(1 - t, 4); }

double easeInOutCubic(double t)
{
    return t < 0.5 ? 4 * t * t * t : 1 - std::pow(-2 * t + 2, 3) / 2;
}

}

Zoom::~Zoom()
{
    if (m_clock)
        m_clock->remove(this);
}

void Zoom::ease(double to, int ms, Curve curve)
{
    m_from = m_value;
    m_to = to;
    m_curve = curve;
    m_elapsed = 0;
    m_seconds = ms / kMillisecondsPerSecond;
    setMode(Mode::Easing);
    attach();
}

void Zoom::follow(double target)
{
    m_target = target;
    setMode(Mode::Following);
    if (!m_clock)
        attach();
}

void Zoom::jump(double value)
{
    setMode(Mode::Still);
    if (value == m_value)
        return;
    m_value = value;
    Q_EMIT valueChanged();
}

void Zoom::setMode(Mode mode)
{
    if (mode == m_mode)
        return;
    const bool wasMoving = moving();
    m_mode = mode;
    if (wasMoving != moving())
        Q_EMIT movingChanged();
}

void Zoom::attach()
{
    FrameClock *clock = FrameClock::of(windowOf(this));
    if (clock == m_clock && clock)
        return;
    if (m_clock)
        m_clock->remove(this);
    m_clock = clock;
    if (m_clock)
        m_clock->add(this);
    else
        finish();
}

double Zoom::curved(double t) const
{
    return m_curve == EaseOut ? easeOutQuart(t) : easeInOutCubic(t);
}

bool Zoom::advance(double dt)
{
    if (m_mode == Mode::Following) {
        m_value += (m_target - m_value) * (1 - std::exp(-dt * m_followRate));
        Q_EMIT valueChanged();
        return true;
    }
    if (m_mode != Mode::Easing) {
        m_clock = nullptr;
        return false;
    }
    m_elapsed += dt;
    const double t = m_seconds > 0 ? std::min(1.0, m_elapsed / m_seconds) : 1.0;
    m_value = m_from + (m_to - m_from) * curved(t);
    Q_EMIT valueChanged();
    if (t < 1.0)
        return true;
    m_clock = nullptr;
    setMode(Mode::Still);
    Q_EMIT arrived();
    return false;
}

bool Zoom::finish()
{
    if (m_mode == Mode::Easing) {
        m_value = m_to;
        Q_EMIT valueChanged();
        setMode(Mode::Still);
        Q_EMIT arrived();
    }
    return true;
}
