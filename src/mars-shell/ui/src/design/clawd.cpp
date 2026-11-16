#include "clawd.h"

#include <QPainter>
#include <QPainterPath>
#include <QQuickWindow>
#include <QRandomGenerator>
#include <cmath>

namespace {

using std::chrono::milliseconds;

constexpr double kBoxWidth = 47.0, kBoxHeight = 38.0;
constexpr double kGridLeft = 0.930769, kCellWidth = (46.7345 - kGridLeft) / 11;
constexpr double kGridTop = 0.938461, kCellHeight = (37.0769 - kGridTop) / 4;
constexpr int kLegColumns[4] = {1, 3, 7, 9};
constexpr int kEyeColumns[2] = {2, 8};
constexpr double kEyeShut = 0.2;
constexpr double kHopHeights[] = {0.10, 0.19, 0.25, 0.27, 0.25, 0.19, 0.10, 0.0};
constexpr milliseconds kHopFrame{40};
constexpr milliseconds kWaveClawHeld{160};
constexpr double kSnoreZPixel = 2.5;
constexpr int kSnoreZCells[10][2] = {{0, 0}, {1, 0}, {2, 0}, {3, 0}, {2, 1},
                                     {1, 2}, {0, 3}, {1, 3}, {2, 3}, {3, 3}};
constexpr double kSnoreZAlphas[3] = {1.0, 0.6, 0.3};
constexpr int kSnoreZCount = 3;

struct DelayRange {
    milliseconds shortest, longest;
};

constexpr milliseconds kBlinkHeld{110};
constexpr DelayRange kBarBlinkEvery{milliseconds(10000), milliseconds(16000)};
constexpr DelayRange kBarShuffleEvery{milliseconds(6000), milliseconds(9000)};
constexpr milliseconds kBarLegStepHeld{140};
constexpr double kBarShuffleChance = 0.75;
constexpr DelayRange kPanelWalkEvery{milliseconds(2000), milliseconds(4000)};
constexpr milliseconds kPanelLegStepHeld{200};
constexpr DelayRange kPanelNudgeEvery{milliseconds(4000), milliseconds(7000)};
constexpr milliseconds kNudgeHeld{450};
constexpr double kNudgeChance = 0.6;
constexpr milliseconds kSnoreStartsAfter{600};
constexpr milliseconds kSnoreZHeld{500};
constexpr milliseconds kSnoreRestHeld{1300};
constexpr DelayRange kPanelGlanceEvery{milliseconds(2500), milliseconds(5000)};
constexpr milliseconds kGlanceHeld{1400};
constexpr double kGlanceChance = 0.3;
constexpr double kGlances[3][2] = {{0, 0.25}, {0.25, 0.1}, {-0.25, 0.1}};

double randomUnit()
{
    return QRandomGenerator::global()->generateDouble();
}

milliseconds randomDelay(DelayRange range)
{
    const double shortest = double(range.shortest.count());
    const double longest = double(range.longest.count());
    return milliseconds(int(shortest + (longest - shortest) * randomUnit()));
}

Clawd::Pose legsPose(double a, double b, double c, double d)
{
    Clawd::Pose p;
    p.legs[0] = a;
    p.legs[1] = b;
    p.legs[2] = c;
    p.legs[3] = d;
    return p;
}

Clawd::Pose blinkPose()
{
    Clawd::Pose p;
    p.eye = kEyeShut;
    return p;
}

void cells(QPainterPath &path, double x0, double y0, double x1, double y1)
{
    path.addRect(QRectF(kGridLeft + x0 * kCellWidth, kGridTop + y0 * kCellHeight,
                        (x1 - x0) * kCellWidth, (y1 - y0) * kCellHeight));
}

QPainterPath crab(const Clawd::Pose &p)
{
    QPainterPath path;
    path.setFillRule(Qt::OddEvenFill);
    cells(path, 1, 0, 10, 3);
    const double eyeHole = 0.5 * p.eye;
    for (int column : kEyeColumns)
        cells(path, column + p.lookX, 1.5 + p.lookY - eyeHole, column + 1 + p.lookX, 1.5 + p.lookY);
    cells(path, 0, 1 - 1.5 * p.claws[0], 1, 2);
    cells(path, 10, 1 - 1.5 * p.claws[1], 11, 2);
    for (int i = 0; i < 4; ++i)
        cells(path, kLegColumns[i], 3, kLegColumns[i] + 1, 4 - 0.5 * p.legs[i]);
    return path;
}

QPainterPath snoreZ(int rise)
{
    const double x = 34.0 + 8.0 * rise, y = -15.0 - 12.0 * rise;
    QPainterPath z;
    for (const auto &cell : kSnoreZCells)
        z.addRect(QRectF(x + cell[0] * kSnoreZPixel, y + cell[1] * kSnoreZPixel, kSnoreZPixel,
                         kSnoreZPixel));
    return z;
}

}

bool Clawd::Pose::operator==(const Pose &o) const
{
    return eye == o.eye && lookX == o.lookX && lookY == o.lookY && claws[0] == o.claws[0]
        && claws[1] == o.claws[1] && legs[0] == o.legs[0] && legs[1] == o.legs[1]
        && legs[2] == o.legs[2] && legs[3] == o.legs[3] && jump == o.jump
        && snoreRise == o.snoreRise;
}

Clawd::Clawd(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAntialiasing(false);
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, [this] {
        if (m_laterArmed) {
            m_laterArmed = false;
            play(std::exchange(m_pending, {}));
        } else {
            nextStep();
        }
    });
    measure();
}

void Clawd::measure()
{
    setImplicitWidth(std::round(m_size * kBoxWidth / kBoxHeight));
    setImplicitHeight(std::round(m_size * (1 + m_headroom)));
}

void Clawd::setColor(const QColor &c)
{
    if (c == m_color)
        return;
    m_color = c;
    Q_EMIT colorChanged();
    update();
}

void Clawd::setSize(int s)
{
    if (s == m_size)
        return;
    m_size = s;
    measure();
    Q_EMIT sizeChanged();
    update();
}

void Clawd::setHeadroom(double h)
{
    if (h == m_headroom)
        return;
    m_headroom = h;
    measure();
    Q_EMIT sizeChanged();
    update();
}

void Clawd::paint(QPainter *p)
{
    const double bodyHeight = m_size, roomHeight = m_size * (1 + m_headroom);
    const double scale = std::min(std::round(m_size * kBoxWidth / kBoxHeight) / kBoxWidth,
                                  bodyHeight / kBoxHeight);
    p->save();
    p->translate(std::round((width() - kBoxWidth * scale) / 2),
                 std::round((height() + roomHeight) / 2 - kBoxHeight * scale)
                     - m_pose.jump * bodyHeight);
    p->scale(scale, scale);
    p->setPen(Qt::NoPen);
    p->setRenderHint(QPainter::Antialiasing, true);
    p->fillPath(crab(m_pose), m_color);
    for (int rise = 0; rise <= m_pose.snoreRise; ++rise) {
        QColor faded = m_color;
        faded.setAlphaF(float(faded.alphaF() * kSnoreZAlphas[std::min(rise, kSnoreZCount - 1)]));
        p->fillPath(snoreZ(rise), faded);
    }
    p->restore();
}

bool Clawd::onScreen() const
{
    return isVisible() && window() && window()->isVisible();
}

void Clawd::itemChange(ItemChange change, const ItemChangeData &data)
{
    QQuickPaintedItem::itemChange(change, data);
    if (change == ItemSceneChange || change == ItemVisibleHasChanged) {
        if (onScreen()) {
            idle();
        } else {
            cancel();
            m_pose = base();
        }
    }
}

void Clawd::setMode(const QString &m)
{
    if (m == m_mode)
        return;
    m_mode = m;
    Q_EMIT modeChanged();
    if (onScreen() && m_steps.empty())
        idle();
}

Clawd::Pose Clawd::base() const
{
    Pose p;
    if (m_mode == u"sleeping")
        p.eye = kEyeShut;
    return p;
}

void Clawd::hop()
{
    std::vector<Step> steps;
    for (double height : kHopHeights) {
        Pose p = base();
        p.jump = height;
        steps.push_back({p, kHopFrame});
    }
    act(std::move(steps));
}

void Clawd::wave()
{
    Pose up = base(), down = base();
    up.claws[0] = up.claws[1] = 1;
    std::vector<Step> steps;
    int frame = 0;
    for (double height : kHopHeights) {
        Pose p = (frame++ % 4 < 2) ? up : down;
        p.jump = height;
        steps.push_back({p, kHopFrame});
    }
    steps.push_back({up, kWaveClawHeld});
    steps.push_back({down, kWaveClawHeld});
    steps.push_back({up, kWaveClawHeld});
    act(std::move(steps));
}

void Clawd::act(std::vector<Step> steps)
{
    if (!onScreen())
        return;
    play(std::move(steps));
}

void Clawd::play(std::vector<Step> steps)
{
    cancel();
    m_steps = std::move(steps);
    std::reverse(m_steps.begin(), m_steps.end());
    nextStep();
}

void Clawd::nextStep()
{
    if (m_steps.empty()) {
        show(base());
        idle();
        return;
    }
    const Step s = m_steps.back();
    m_steps.pop_back();
    show(s.first);
    m_timer.start(s.second);
}

void Clawd::idle()
{
    cancel();
    show(base());
    if (!onScreen())
        return;
    if (m_lively)
        idleInPanel();
    else
        idleInBar();
}

void Clawd::idleInBar()
{
    const double chance = randomUnit();
    if (m_mode == u"working" && chance < kBarShuffleChance) {
        later(randomDelay(kBarShuffleEvery), {{legsPose(1, 0, 1, 0), kBarLegStepHeld},
                                              {legsPose(0, 1, 0, 1), kBarLegStepHeld},
                                              {legsPose(1, 0, 1, 0), kBarLegStepHeld}});
        return;
    }
    later(randomDelay(kBarBlinkEvery), {{blinkPose(), kBlinkHeld}});
}

void Clawd::idleInPanel()
{
    const double chance = randomUnit();
    if (m_mode == u"working") {
        later(randomDelay(kPanelWalkEvery), {{legsPose(1, 0, 1, 0), kPanelLegStepHeld},
                                             {legsPose(0, 1, 0, 1), kPanelLegStepHeld}});
    } else if (m_mode == u"needs") {
        Pose nudge;
        nudge.claws[1] = 0.5;
        const Step step = chance < kNudgeChance ? Step{nudge, kNudgeHeld}
                                                : Step{blinkPose(), kBlinkHeld};
        later(randomDelay(kPanelNudgeEvery), {step});
    } else if (m_mode == u"sleeping") {
        later(kSnoreStartsAfter, snore());
    } else if (chance < kGlanceChance) {
        const auto &glance = kGlances[QRandomGenerator::global()->bounded(3)];
        Pose look;
        look.lookX = glance[0];
        look.lookY = glance[1];
        later(randomDelay(kPanelGlanceEvery), {{look, kGlanceHeld}});
    } else {
        later(randomDelay(kPanelGlanceEvery), {{blinkPose(), kBlinkHeld}});
    }
}

std::vector<Clawd::Step> Clawd::snore()
{
    std::vector<Step> steps;
    for (int rise = 0; rise < kSnoreZCount; ++rise) {
        Pose p = blinkPose();
        p.snoreRise = rise;
        steps.push_back({p, kSnoreZHeld});
    }
    steps.push_back({blinkPose(), kSnoreRestHeld});
    return steps;
}

void Clawd::later(std::chrono::milliseconds delay, std::vector<Step> steps)
{
    m_pending = std::move(steps);
    m_laterArmed = true;
    m_timer.start(delay);
}

void Clawd::show(const Pose &p)
{
    if (p == m_pose)
        return;
    m_pose = p;
    update();
}

void Clawd::cancel()
{
    m_timer.stop();
    m_laterArmed = false;
    m_steps.clear();
    m_pending.clear();
}
