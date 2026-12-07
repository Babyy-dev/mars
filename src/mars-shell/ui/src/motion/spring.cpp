#include "spring.h"

#include <QFile>
#include <QHash>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaProperty>
#include <QQuickItem>
#include <QQuickWindow>
#include <algorithm>
#include <cmath>
#include <ctime>
#include <numbers>

namespace {

constexpr double kFirstFrameSeconds = 1.0 / 60;
constexpr double kLongestFrameSeconds = 0.05;
constexpr double kEnvelopeSettledDistance = 1e-3;

}

double monotonicNow()
{
    timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return double(now.tv_sec) + double(now.tv_nsec) * 1e-9;
}

bool presenting(QQuickWindow *window)
{
    return window
           && (window->isVisible() || window->property(FrameClock::kDrawnOffscreen).toBool());
}

QQuickWindow *windowOf(QObject *object)
{
    for (; object; object = object->parent())
        if (auto *item = qobject_cast<QQuickItem *>(object))
            return item->window();
    return nullptr;
}

FrameClock *FrameClock::of(QQuickWindow *window)
{
    if (!window)
        return nullptr;
    if (auto *clock = window->findChild<FrameClock *>(QString(), Qt::FindDirectChildrenOnly))
        return clock;
    return new FrameClock(window);
}

void FrameClock::attach(QQuickWindow *window)
{
    of(window);
}

bool FrameClock::busy(QQuickWindow *window)
{
    auto *clock =
        window ? window->findChild<FrameClock *>(QString(), Qt::FindDirectChildrenOnly) : nullptr;
    return clock && !clock->idle();
}

bool FrameClock::springsMoving(QQuickWindow *window)
{
    auto *clock =
        window ? window->findChild<FrameClock *>(QString(), Qt::FindDirectChildrenOnly) : nullptr;
    return clock && std::any_of(clock->m_items.begin(), clock->m_items.end(), [](Animated *a) {
               return dynamic_cast<Spring *>(a) != nullptr;
           });
}

FrameClock::FrameClock(QQuickWindow *window) : QObject(window), m_window(window)
{
    connect(window, &QQuickWindow::afterAnimating, this, &FrameClock::tick);
    connect(window, &QWindow::visibleChanged, this, &FrameClock::visibilityChanged);
    connect(window, &QQuickWindow::frameSwapped, this, &FrameClock::frameSwapped,
            Qt::DirectConnection);
}

void FrameClock::frameSwapped()
{
    if (m_awaitingFirstFrame.exchange(false))
        m_firstFrameAt.store(monotonicNow());
}

double FrameClock::secondsSinceLastFrame(double now) const
{
    if (m_awaitingFirstFrame.load())
        return 0;
    const double since = std::max(m_lastTick, m_firstFrameAt.load());
    return std::clamp(now - since, 0.0, kLongestFrameSeconds);
}

bool FrameClock::idle() const
{
    return std::none_of(m_items.begin(), m_items.end(), [](Animated *a) { return a; });
}

void FrameClock::add(Animated *animated)
{
    if (std::find(m_items.begin(), m_items.end(), animated) != m_items.end())
        return;
    const bool wasIdle = idle();
    m_items.push_back(animated);
    if (wasIdle && !m_ticking) {
        m_lastTick = -1;
        m_window->update();
    }
}

void FrameClock::remove(Animated *animated)
{
    auto it = std::find(m_items.begin(), m_items.end(), animated);
    if (it == m_items.end())
        return;
    if (m_ticking)
        *it = nullptr;
    else
        m_items.erase(it);
}

void FrameClock::tick()
{
    if (m_items.empty())
        return;
    const double now = monotonicNow();
    const double dt = m_lastTick < 0 ? kFirstFrameSeconds : secondsSinceLastFrame(now);
    m_lastTick = now;
    m_ticking = true;
    const size_t count = m_items.size();
    for (size_t i = 0; i < count; ++i) {
        Animated *animated = m_items[i];
        if (animated && !animated->advance(dt) && m_items[i] == animated)
            m_items[i] = nullptr;
    }
    m_ticking = false;
    std::erase(m_items, nullptr);
    if (!m_items.empty())
        m_window->update();
    else
        m_lastTick = -1;
}

void FrameClock::visibilityChanged(bool visible)
{
    m_awaitingFirstFrame.store(visible);
    if (visible) {
        if (!m_items.empty()) {
            m_lastTick = -1;
            m_window->update();
        }
        return;
    }
    m_ticking = true;
    for (Animated *&animated : m_items)
        if (animated && animated->finish())
            animated = nullptr;
    m_ticking = false;
    std::erase(m_items, nullptr);
}

Spring::Spring(QObject *parent) : QObject(parent)
{
    setFeel(Feels::glide());
}

Spring::~Spring()
{
    if (m_clock)
        m_clock->remove(this);
}

void Spring::setFeel(QPointF feel)
{
    if (feel == m_feel)
        return;
    m_feel = feel;
    motion::stiffness(feel.x(), feel.y(), m_k, m_c);
    Q_EMIT feelChanged();
}

void Spring::setPrecision(double precision)
{
    if (precision == m_precision)
        return;
    m_precision = precision;
    Q_EMIT precisionChanged();
}

double Spring::speedPeakingAt(double distance) const
{
    return distance * std::sqrt(m_k) * std::numbers::e;
}

void Spring::setValue(double value)
{
    m_valueSet = true;
    if (value == m_value)
        return;
    m_value = value;
    Q_EMIT valueChanged();
    if (m_complete && !atRest())
        start();
}

void Spring::setTarget(double target)
{
    if (target == m_target)
        return;
    m_target = target;
    Q_EMIT targetChanged();
    if (m_complete && !atRest())
        start();
}

void Spring::setSpeed(double speed)
{
    if (speed == m_speed)
        return;
    m_speed = speed;
    Q_EMIT valueChanged();
    if (m_complete && m_speed != 0)
        start();
}

void Spring::jump(double value)
{
    const bool moved = value != m_value || m_speed != 0;
    const bool retargeted = value != m_target;
    m_value = m_target = value;
    m_speed = 0;
    if (retargeted)
        Q_EMIT targetChanged();
    if (moved)
        Q_EMIT valueChanged();
    stop();
}

void Spring::stop()
{
    m_speed = 0;
    if (!m_running)
        return;
    if (m_clock)
        m_clock->remove(this);
    m_running = false;
    Q_EMIT runningChanged();
}

void Spring::componentComplete()
{
    m_complete = true;
    if (m_valueSet) {
        if (m_value != m_target)
            start();
        return;
    }
    if (m_value != m_target) {
        m_value = m_target;
        Q_EMIT valueChanged();
    }
}

void Spring::start()
{
    if (m_running)
        return;
    QQuickWindow *window = windowOf(this);
    if (!presenting(window)) {
        m_value = m_target;
        m_speed = 0;
        Q_EMIT valueChanged();
        Q_EMIT settled();
        return;
    }
    if (m_clock && m_clock->parent() != window)
        m_clock->remove(this);
    m_clock = FrameClock::of(window);
    m_clock->add(this);
    m_running = true;
    Q_EMIT runningChanged();
}

bool Spring::advance(double dt)
{
    const bool moving = motion::step(m_value, m_speed, m_target, m_k, m_c, dt, m_precision);
    Q_EMIT valueChanged();
    if (moving)
        return true;
    m_running = false;
    Q_EMIT runningChanged();
    Q_EMIT settled();
    return m_running;
}

bool Spring::finish()
{
    m_value = m_target;
    m_speed = 0;
    m_running = false;
    Q_EMIT valueChanged();
    Q_EMIT runningChanged();
    Q_EMIT settled();
    return true;
}

Envelope::~Envelope()
{
    if (m_clock)
        m_clock->remove(this);
}

void Envelope::setTarget(double target)
{
    if (target == m_target)
        return;
    m_target = target;
    Q_EMIT targetChanged();
    if (m_running || target == m_value)
        return;
    QQuickWindow *window = windowOf(this);
    if (!presenting(window)) {
        jump(target);
        return;
    }
    m_clock = FrameClock::of(window);
    m_clock->add(this);
    m_running = true;
}

void Envelope::jump(double value)
{
    m_value = m_target = value;
    if (m_running && m_clock)
        m_clock->remove(this);
    m_running = false;
    Q_EMIT valueChanged();
    Q_EMIT targetChanged();
}

bool Envelope::advance(double dt)
{
    const double timeConstant = m_target > m_value ? m_feel.x() : m_feel.y();
    m_value += (m_target - m_value) * (1 - std::exp(-dt / timeConstant));
    bool moving = true;
    if (std::abs(m_target - m_value) < kEnvelopeSettledDistance) {
        m_value = m_target;
        moving = false;
        m_running = false;
    }
    Q_EMIT valueChanged();
    return moving;
}

bool Envelope::finish()
{
    m_value = m_target;
    m_running = false;
    Q_EMIT valueChanged();
    return true;
}

FrameTicker::FrameTicker(QObject *parent) : QObject(parent)
{
    m_wake.setSingleShot(true);
    connect(&m_wake, &QTimer::timeout, this, &FrameTicker::followWindow);
}

FrameTicker::~FrameTicker()
{
    if (m_clock)
        m_clock->remove(this);
}

void FrameTicker::setRunning(bool running)
{
    if (running == m_running)
        return;
    m_running = running;
    Q_EMIT runningChanged();
    if (m_complete)
        followWindow();
}

void FrameTicker::setInterval(int interval)
{
    if (interval == m_interval)
        return;
    m_interval = interval;
    Q_EMIT intervalChanged();
}

void FrameTicker::componentComplete()
{
    m_complete = true;
    for (QObject *ancestor = parent(); ancestor; ancestor = ancestor->parent()) {
        if (auto *item = qobject_cast<QQuickItem *>(ancestor)) {
            connect(item, &QQuickItem::windowChanged, this, &FrameTicker::followWindow);
            break;
        }
    }
    followWindow();
}

void FrameTicker::followWindow()
{
    if (m_clock)
        m_clock->remove(this);
    m_clock = nullptr;
    if (!m_running) {
        m_wake.stop();
        m_lastTickAt = -1;
        return;
    }
    m_clock = FrameClock::of(windowOf(this));
    if (m_clock)
        m_clock->add(this);
}

bool FrameTicker::advance(double dt)
{
    if (m_interval <= 0) {
        Q_EMIT tick(dt);
        return m_running;
    }
    const double now = monotonicNow();
    Q_EMIT tick(m_lastTickAt < 0 ? dt : now - m_lastTickAt);
    m_lastTickAt = now;
    if (m_running)
        m_wake.start(m_interval);
    return false;
}

namespace {

struct FeelTable {
    QHash<QString, QPointF> springs, envelopes;
    QHash<QString, double> numbers;
};

QHash<QString, QPointF> pairs(const QJsonObject &table, QStringView first, QStringView second)
{
    QHash<QString, QPointF> out;
    for (auto it = table.begin(); it != table.end(); ++it) {
        const QJsonObject entry = it.value().toObject();
        out.insert(it.key(),
                   QPointF(entry.value(first).toDouble(), entry.value(second).toDouble()));
    }
    return out;
}

FeelTable readFeels()
{
    QFile file(QStringLiteral(":/feels.json"));
    if (!file.open(QIODevice::ReadOnly))
        qFatal("mars-ui: no feels.json in the build");
    QJsonParseError error;
    const QJsonObject root = QJsonDocument::fromJson(file.readAll(), &error).object();
    if (error.error != QJsonParseError::NoError)
        qFatal("mars-ui: feels.json: %s", qPrintable(error.errorString()));
    FeelTable table;
    table.springs = pairs(root.value(u"springs").toObject(), u"response", u"damping");
    table.envelopes = pairs(root.value(u"envelopes").toObject(), u"attack", u"release");
    const QJsonObject numbers = root.value(u"numbers").toObject();
    for (auto it = numbers.begin(); it != numbers.end(); ++it)
        table.numbers.insert(it.key(), it.value().toDouble());
    return table;
}

const FeelTable &feels()
{
    static const FeelTable table = readFeels();
    return table;
}

}

QPointF Feels::spring(const QString &name)
{
    const auto it = feels().springs.constFind(name);
    if (it == feels().springs.cend() || it->x() <= 0 || it->y() <= 0)
        qFatal("mars-ui: feels.json has no spring %s", qPrintable(name));
    return *it;
}

QPointF Feels::envelope(const QString &name)
{
    const auto it = feels().envelopes.constFind(name);
    if (it == feels().envelopes.cend() || it->x() <= 0 || it->y() <= 0)
        qFatal("mars-ui: feels.json has no envelope %s", qPrintable(name));
    return *it;
}

double Feels::number(const QString &name)
{
    const auto it = feels().numbers.constFind(name);
    if (it == feels().numbers.cend())
        qFatal("mars-ui: feels.json has no number %s", qPrintable(name));
    return *it;
}

void Feels::load()
{
    Feels everyFeel;
    const QMetaObject *meta = everyFeel.metaObject();
    for (int i = meta->propertyOffset(); i < meta->propertyCount(); ++i)
        meta->property(i).read(&everyFeel);
}
