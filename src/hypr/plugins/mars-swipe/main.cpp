#include <hyprland/src/includes.hpp>
#include <hyprland/src/Compositor.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/config/ConfigValue.hpp>
#include <hyprland/src/config/values/types/BoolValue.hpp>
#include <hyprland/src/config/values/types/FloatValue.hpp>
#include <hyprland/src/config/shared/animation/AnimationTree.hpp>
#include <hyprland/src/animation/AnimationManager.hpp>
#include <hyprland/src/desktop/state/FocusState.hpp>
#include <hyprland/src/devices/IPointer.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/managers/input/InputManager.hpp>
#include <hyprland/src/helpers/signal/Signal.hpp>
#include <hyprland/src/managers/input/trackpad/GestureTypes.hpp>
#include <hyprland/src/managers/input/trackpad/gestures/ITrackpadGesture.hpp>
#include <hyprland/src/output/Monitor.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/state/WorkspaceState.hpp>
#include <hyprland/src/workspace/HLWorkspace.hpp>
#include <hyprutils/animation/AnimatedVariable.hpp>
#include <hyprutils/animation/AnimationConfig.hpp>
#include <hyprutils/animation/AnimationManager.hpp>
#include <aquamarine/input/Input.hpp>

#define private public
#include <hyprland/src/managers/input/UnifiedWorkspaceSwipeGesture.hpp>
#include <hyprland/src/managers/input/trackpad/gestures/WorkspaceSwipeGesture.hpp>
#undef private

#include <fcntl.h>
#include <linux/input.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include <algorithm>
#include <array>
#include <cerrno>
#include <cmath>
#include <cstdint>
#include <ctime>
#include <deque>
#include <numbers>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

using Hyprutils::Animation::CBaseAnimatedVariable;
using Hyprutils::Animation::SAnimationPropertyConfig;
using Hyprutils::Animation::SSpringCurve;

float CBaseAnimatedVariable::* springVelocityMember();

template <float CBaseAnimatedVariable::* MEMBER>
struct SSpringVelocityAccess {
    friend float CBaseAnimatedVariable::* springVelocityMember() {
        return MEMBER;
    }
};
template struct SSpringVelocityAccess<&CBaseAnimatedVariable::m_fSpringVelocity>;

namespace {

using Begin  = void (*)(CWorkspaceSwipeGesture*, const ITrackpadGesture::STrackpadGestureBegin&);
using Update = void (*)(CWorkspaceSwipeGesture*, const ITrackpadGesture::STrackpadGestureUpdate&);
using End    = void (*)(CWorkspaceSwipeGesture*, const ITrackpadGesture::STrackpadGestureEnd&);

constexpr const char* SPRING_NAME     = "mars_swipe";
constexpr const char* SPRING_CURVE    = "spring:mars_swipe";
constexpr double      RUBBER          = 0.55;
constexpr double      VELOCITY_WINDOW = 70.0;
constexpr double      REST_START      = 20.0;
constexpr double      REST_SPAN       = 60.0;
constexpr double      MAX_PAGES_PER_S = 20.0;
constexpr double      MAX_PROGRESS_V  = 80.0;
constexpr double      FLOOR_PROGRESS  = 0.02;
constexpr double      FLICK_SPEED     = 1.2;
constexpr double      FLICK_MM_S      = 100.0;
constexpr float       DEFAULT_PAGE_MM = 32.F;
constexpr double      HOME_OVERSHOOT  = 0.0017;
constexpr double      PAGE_OVERSHOOT  = 0.0033;

HANDLE         PHANDLE      = nullptr;
CFunctionHook* g_beginHook  = nullptr;
CFunctionHook* g_updateHook = nullptr;
CFunctionHook* g_endHook    = nullptr;
CHyprSignalListener g_renderListener;

SP<Config::Values::CBoolValue>  g_enabled;
SP<Config::Values::CFloatValue> g_response;
SP<Config::Values::CFloatValue> g_dampingRatio;
SP<Config::Values::CFloatValue> g_projection;
SP<Config::Values::CFloatValue> g_stretch;
SP<Config::Values::CFloatValue> g_pageMm;

struct SSample {
    uint32_t time;
    double   position;
};

struct SSwipe {
    bool                active  = false;
    uint64_t            session = 0;
    double              raw     = 0;
    double              finger  = 0;
    bool                caught  = false;
    int                 caughtSign = 0;
    bool                edge       = false;
    bool                beyond     = false;
    bool                evdev      = false;
    uint32_t            fingers    = 0;
    Vector2D            gain;
    std::deque<SSample> samples;
};

struct STouch {
    int id = -1;
    int x  = 0;
    int y  = 0;
};

struct SPad {
    int                 fd     = -1;
    wl_event_source*    source = nullptr;
    std::string         node;
    std::vector<STouch> slots;
    int                 slot    = 0;
    double              resX    = 1;
    double              resY    = 1;
    bool                dropped = false;
    std::vector<STouch> last;
};

struct STracked {
    PHLWORKSPACEREF               workspace;
    WP<CBaseAnimatedVariable>     var;
    SP<SAnimationPropertyConfig>  config;
    std::string                   originalName;
    SP<SAnimationPropertyConfig>  original;
    bool                          rubber = false;
};

SSwipe                g_swipe;
std::vector<STracked> g_tracked;
SPad                  g_pad;

int sign(double v) {
    return v < 0 ? -1 : (v > 0 ? 1 : 0);
}

double stretchLimit(double page) {
    return std::max<double>(g_stretch->value(), 0.01) * page;
}

double rubber(double x, double page) {
    const double A = std::abs(x);
    const double L = stretchLimit(page);
    return sign(x) * RUBBER * A * L / (L + RUBBER * A);
}

double rubberSlope(double x, double page) {
    const double L = stretchLimit(page);
    const double D = L + RUBBER * std::abs(x);
    return RUBBER * L * L / (D * D);
}

double unrubber(double y, double page) {
    const double L = stretchLimit(page);
    const double A = std::min(std::abs(y), L * 0.99);
    return sign(y) * A * L / (RUBBER * (L - A));
}

bool verticalStyle(const PHLWORKSPACE& ws) {
    const auto& STYLE = ws->m_renderOffset->getStyle();
    return STYLE == "slidevert" || STYLE.starts_with("slidefadevert");
}

double axis(const Vector2D& v, bool vertical) {
    return vertical ? v.y : v.x;
}

Vector2D onAxis(double v, bool vertical) {
    return vertical ? Vector2D{0.0, v} : Vector2D{v, 0.0};
}

double swipeDistance() {
    static auto PDIST = CConfigValue<Config::INTEGER>("gestures:workspace_swipe_distance");
    return std::clamp<double>(*PDIST, 1.0, UINT32_MAX);
}

double pageSize(const PHLMONITOR& mon, bool vertical) {
    static auto PGAP = CConfigValue<Config::INTEGER>("general:gaps_workspaces");
    return axis(mon->m_size, vertical) + *PGAP;
}

bool swipeForever() {
    static auto PFOREVER = CConfigValue<Config::INTEGER>("gestures:workspace_swipe_forever");
    return *PFOREVER;
}

bool inverted() {
    static auto PINVERT = CConfigValue<Config::INTEGER>("gestures:workspace_swipe_invert");
    return *PINVERT;
}

double cancelRatio() {
    static auto PRATIO = CConfigValue<Config::FLOAT>("gestures:workspace_swipe_cancel_ratio");
    return *PRATIO;
}

STracked* tracked(const PHLWORKSPACE& ws) {
    for (auto& t : g_tracked) {
        if (t.workspace.lock() == ws)
            return &t;
    }
    return nullptr;
}

bool springRunning(const PHLWORKSPACE& ws) {
    const auto* T = ws ? tracked(ws) : nullptr;
    return T && ws->m_renderOffset && T->var.get() == ws->m_renderOffset.get() && ws->m_renderOffset->isBeingAnimated() &&
        ws->m_renderOffset->getConfig().lock() == T->config;
}

void restoreConfig(STracked& t) {
    if (t.var.expired() || t.var->getConfig().lock() != t.config)
        return;
    SP<SAnimationPropertyConfig> back;
    if (!t.originalName.empty())
        back = Config::animationTree()->getAnimationPropertyConfig(t.originalName);
    t.var->setConfig(back ? back : t.original);
}

void onSpringEnd(WP<CBaseAnimatedVariable> var) {
    std::erase_if(g_tracked, [&var](STracked& t) {
        if (t.var.expired())
            return true;
        if (t.var.get() != var.get())
            return false;
        restoreConfig(t);
        return true;
    });
}

struct SSpringShape {
    double w0;
    double zeta;
};

SSpringShape springShape() {
    return {
        .w0   = 2.0 * std::numbers::pi / std::max<double>(g_response->value(), 0.05),
        .zeta = std::max<double>(g_dampingRatio->value(), 0.1),
    };
}

double overshoot(double remaining, double towardGoal, const SSpringShape& shape) {
    const double S0    = -remaining;
    const double V0    = towardGoal;
    const double W0    = shape.w0;
    const double GAMMA = shape.zeta * W0;

    if (shape.zeta < 1.0 - 1e-6) {
        const double WD = std::sqrt(W0 * W0 - GAMMA * GAMMA);
        const double K  = (GAMMA * V0 + W0 * W0 * S0) / WD;
        double       th = std::atan2(V0, K);
        if (th <= 0.0)
            th += std::numbers::pi;
        double peak = 0.0;
        for (const double THETA : {th, th + std::numbers::pi}) {
            const double T = THETA / WD;
            peak           = std::max(peak, std::exp(-GAMMA * T) * (S0 * std::cos(THETA) + (V0 + GAMMA * S0) / WD * std::sin(THETA)));
        }
        return peak;
    }

    if (shape.zeta <= 1.0 + 1e-6) {
        const double B = V0 + GAMMA * S0;
        if (B == 0.0)
            return 0.0;
        const double T = V0 / (GAMMA * B);
        return T > 0.0 ? std::max(0.0, std::exp(-GAMMA * T) * (S0 + B * T)) : 0.0;
    }

    const double ROOT = std::sqrt(GAMMA * GAMMA - W0 * W0);
    const double R1   = -GAMMA + ROOT;
    const double R2   = -GAMMA - ROOT;
    const double A    = (V0 - R2 * S0) / (R1 - R2);
    const double B    = S0 - A;
    if (A * R1 == 0.0)
        return 0.0;
    const double ARG = -B * R2 / (A * R1);
    if (ARG <= 1.0)
        return 0.0;
    const double T = std::log(ARG) / (R1 - R2);
    return std::max(0.0, A * std::exp(R1 * T) + B * std::exp(R2 * T));
}

double capVelocity(double distancePx, double velocityPx, double limitPx) {
    const double REMAINING = std::abs(distancePx);
    const double TOWARD    = velocityPx * sign(distancePx);
    const auto   SHAPE     = springShape();
    const double LIMIT     = limitPx + overshoot(REMAINING, 0.0, SHAPE);
    if (REMAINING < 0.5 || TOWARD <= 0.0 || overshoot(REMAINING, TOWARD, SHAPE) <= LIMIT)
        return velocityPx;

    double lo = 0.0, hi = TOWARD;
    for (int i = 0; i < 40; i++) {
        const double MID = (lo + hi) / 2.0;
        (overshoot(REMAINING, MID, SHAPE) <= LIMIT ? lo : hi) = MID;
    }
    return lo * sign(distancePx);
}

std::string configName(const SP<SAnimationPropertyConfig>& cfg) {
    for (const char* name : {"workspacesIn", "workspacesOut", "workspaces"}) {
        if (Config::animationTree()->getAnimationPropertyConfig(name) == cfg)
            return name;
    }
    return {};
}

void registerSpring(double distancePx) {
    const auto   SHAPE = springShape();
    const double SPAN  = std::max(std::abs(distancePx), 1.0);
    Animation::mgr()->addSpringWithName(SPRING_NAME,
                                        SSpringCurve{
                                            .stiffness       = sc<float>(SHAPE.w0 * SHAPE.w0),
                                            .damping         = sc<float>(2.0 * SHAPE.zeta * SHAPE.w0),
                                            .mass            = 1.F,
                                            .valueEpsilon    = sc<float>(0.25 / SPAN),
                                            .velocityEpsilon = sc<float>(2.0 / SPAN),
                                        });
}

void applySpring(const PHLWORKSPACE& ws, const Vector2D& from, double velocityPx, bool vertical, bool rubberBand) {
    if (!ws || !ws->m_renderOffset)
        return;

    auto&          var  = ws->m_renderOffset;
    const Vector2D GOAL = var->goal();
    const double   DIST = axis(GOAL - from, vertical);
    if (std::abs(DIST) < 0.5)
        return;

    const auto CURRENT = var->getConfig().lock();
    const auto VALUES  = CURRENT ? CURRENT->pValues.lock() : nullptr;
    if (!VALUES || VALUES->internalEnabled == 0)
        return;

    const auto* BEFORE = tracked(ws);
    const bool  OURS   = BEFORE && CURRENT == BEFORE->config;

    auto cfg              = makeShared<SAnimationPropertyConfig>(*VALUES);
    cfg->overridden       = true;
    cfg->internalBezier   = SPRING_CURVE;
    cfg->pValues          = cfg;
    cfg->pParentAnimation = {};

    registerSpring(DIST);
    var->setCallbackOnEnd(nullptr);
    var->setValueAndWarp(from);
    var->setConfig(cfg);
    *var                           = GOAL;
    (*var).*springVelocityMember() = sc<float>(std::clamp(velocityPx / DIST, -MAX_PROGRESS_V, MAX_PROGRESS_V));

    auto* entry = tracked(ws);
    if (!entry) {
        entry            = &g_tracked.emplace_back();
        entry->workspace = ws;
    }
    entry->var = var;
    if (!OURS) {
        entry->originalName = configName(CURRENT);
        entry->original     = CURRENT;
    }
    entry->config = cfg;
    entry->rubber = rubberBand;

    var->setCallbackOnEnd([](WP<CBaseAnimatedVariable> self) { onSpringEnd(self); });
}

double releaseVelocity(uint32_t endTime) {
    if (g_swipe.samples.size() < 2)
        return 0.0;

    const auto AGE = [endTime](uint32_t t) { return sc<double>(sc<int32_t>(endTime - t)) / 1000.0; };

    std::vector<SSample> recent;
    for (const auto& s : g_swipe.samples) {
        if (AGE(s.time) <= VELOCITY_WINDOW)
            recent.push_back(s);
    }
    if (recent.size() < 2)
        return 0.0;

    double meanT = 0, meanX = 0;
    for (const auto& s : recent) {
        meanT += -AGE(s.time);
        meanX += s.position;
    }
    meanT /= recent.size();
    meanX /= recent.size();

    double num = 0, den = 0;
    for (const auto& s : recent) {
        const double T = -AGE(s.time) - meanT;
        num += T * (s.position - meanX);
        den += T * T;
    }
    if (den < 1.0)
        return 0.0;

    const double SLOPE = num / den * 1000.0;
    const double REST  = std::clamp(1.0 - (AGE(recent.back().time) - REST_START) / REST_SPAN, 0.0, 1.0);
    return SLOPE * REST;
}

bool sessionLive() {
    return g_swipe.active && g_enabled->value() && g_pUnifiedWorkspaceSwipe && g_pUnifiedWorkspaceSwipe->sessionID() == g_swipe.session &&
        g_pUnifiedWorkspaceSwipe->isGestureInProgress();
}

bool sessionMatches(CWorkspaceSwipeGesture* self) {
    return self->m_sessionID && self->m_sessionID == g_swipe.session && sessionLive();
}

double pageMm() {
    return std::max<double>(g_pageMm->value(), 1.0);
}

void drive(double step, uint32_t timeUs) {
    auto&      uni   = *g_pUnifiedWorkspaceSwipe;
    const auto BEGIN = uni.m_workspaceBegin;

    g_swipe.raw += step;
    g_swipe.finger += step;
    g_swipe.samples.push_back({timeUs, g_swipe.finger});
    while (g_swipe.samples.size() > 64)
        g_swipe.samples.pop_front();
    if (step == 0.0)
        return;

    if (g_swipe.caught && sign(g_swipe.raw) != g_swipe.caughtSign)
        g_swipe.caught = false;
    if (g_swipe.caught)
        uni.m_initialDirection = 0;

    uni.update(g_swipe.raw);

    if (!uni.isGestureInProgress() || uni.sessionID() != g_swipe.session) {
        g_swipe.active = false;
        return;
    }
    if (uni.m_workspaceBegin != BEGIN) {
        g_swipe.raw = uni.m_delta;
        g_swipe.samples.clear();
        return;
    }
    if (g_swipe.caught)
        uni.m_initialDirection = 0;

    const auto MON = uni.m_monitor.lock();
    if (!MON || !BEGIN || !BEGIN->m_renderOffset)
        return;

    const bool   VERTICAL = verticalStyle(BEGIN);
    const double PAGE     = pageSize(MON, VERTICAL);
    const double D        = swipeDistance();

    g_swipe.edge   = false;
    g_swipe.beyond = false;

    if (uni.m_initialDirection != 0 && uni.m_initialDirection != sign(g_swipe.raw)) {
        g_swipe.raw = 0;
        return;
    }

    if (uni.m_delta == 0 && g_swipe.raw != 0) {
        g_swipe.edge = true;
        uni.setPreviewOffset(BEGIN, onAxis(-rubber(g_swipe.raw / D * PAGE, PAGE), VERTICAL));
        BEGIN->updateWindowDecos();
        g_pHyprRenderer->damageMonitor(MON);
        return;
    }

    if (swipeForever() || std::abs(g_swipe.raw) <= D || std::abs(uni.m_delta) < D)
        return;

    PHLWORKSPACE neighbor;
    for (const auto& p : uni.m_participants) {
        if (const auto WS = p.workspace.lock(); WS && WS != BEGIN)
            neighbor = WS;
    }
    if (!neighbor || !neighbor->m_renderOffset)
        return;

    const int    SIDE  = sign(g_swipe.raw);
    const double OVER  = rubber((std::abs(g_swipe.raw) - D) / D * PAGE, PAGE);
    const double SHOWN = -SIDE * (PAGE + OVER);
    g_swipe.beyond     = true;
    uni.setPreviewOffset(BEGIN, onAxis(SHOWN, VERTICAL));
    uni.setPreviewOffset(neighbor, onAxis(SHOWN + SIDE * PAGE, VERTICAL));
    BEGIN->updateWindowDecos();
    neighbor->updateWindowDecos();
    g_pHyprRenderer->damageMonitor(MON);
}

bool padDriving() {
    return g_swipe.evdev && g_pad.fd >= 0 && sessionLive();
}

void padWatch(bool on) {
    if (g_pad.source)
        wl_event_source_fd_update(g_pad.source, on ? WL_EVENT_READABLE : 0);
}

void closePad() {
    if (g_pad.source)
        wl_event_source_remove(g_pad.source);
    if (g_pad.fd >= 0)
        close(g_pad.fd);
    g_pad = {};
}

std::vector<STouch> padTouches() {
    std::vector<STouch> out;
    for (const auto& s : g_pad.slots) {
        if (s.id >= 0)
            out.push_back(s);
    }
    return out;
}

bool resyncPad() {
    std::vector<int32_t> buf(g_pad.slots.size() + 1);
    for (const auto& [code, member] : std::array<std::pair<int, int STouch::*>, 3>{{{ABS_MT_TRACKING_ID, &STouch::id}, {ABS_MT_POSITION_X, &STouch::x}, {ABS_MT_POSITION_Y, &STouch::y}}}) {
        buf[0] = code;
        if (ioctl(g_pad.fd, EVIOCGMTSLOTS(buf.size() * sizeof(int32_t)), buf.data()) < 0)
            return false;
        for (size_t i = 0; i < g_pad.slots.size(); i++)
            g_pad.slots[i].*member = buf[i + 1];
    }
    input_absinfo slot{};
    if (ioctl(g_pad.fd, EVIOCGABS(ABS_MT_SLOT), &slot) < 0)
        return false;
    g_pad.slot    = slot.value;
    g_pad.dropped = false;
    g_pad.last    = padTouches();
    return true;
}

void padFrame(uint32_t timeUs) {
    auto now = padTouches();
    if (padDriving() && g_swipe.gain != Vector2D{}) {
        std::vector<Vector2D> moves;
        for (const auto& n : now) {
            for (const auto& l : g_pad.last) {
                if (n.id == l.id)
                    moves.emplace_back((n.x - l.x) / g_pad.resX, (n.y - l.y) / g_pad.resY);
            }
        }
        const size_t KEEP = g_swipe.fingers ? std::min<size_t>(g_swipe.fingers, moves.size()) : moves.size();
        std::ranges::partial_sort(moves, moves.begin() + KEEP, std::ranges::greater{}, [](const Vector2D& v) { return v.size(); });
        Vector2D mean;
        for (size_t i = 0; i < KEEP; i++)
            mean = mean + moves[i] / KEEP;
        if (KEEP)
            drive((g_swipe.gain.x * mean.x + g_swipe.gain.y * mean.y) / pageMm() * swipeDistance(), timeUs);
    }
    g_pad.last = std::move(now);
}

void padEvent(const input_event& ev) {
    if (ev.type == EV_SYN) {
        if (ev.code == SYN_DROPPED)
            g_pad.dropped = true;
        else if (ev.code == SYN_REPORT && g_pad.dropped)
            resyncPad();
        else if (ev.code == SYN_REPORT)
            padFrame(sc<uint32_t>(sc<uint64_t>(ev.input_event_sec) * 1000000U + ev.input_event_usec));
        return;
    }
    if (g_pad.dropped || ev.type != EV_ABS)
        return;
    if (ev.code == ABS_MT_SLOT) {
        g_pad.slot = ev.value;
        return;
    }
    if (g_pad.slot < 0 || sc<size_t>(g_pad.slot) >= g_pad.slots.size())
        return;
    auto& s = g_pad.slots[g_pad.slot];
    if (ev.code == ABS_MT_TRACKING_ID)
        s.id = ev.value;
    else if (ev.code == ABS_MT_POSITION_X)
        s.x = ev.value;
    else if (ev.code == ABS_MT_POSITION_Y)
        s.y = ev.value;
}

bool drainPad() {
    std::array<input_event, 64> buf;
    while (g_pad.fd >= 0) {
        const ssize_t N = read(g_pad.fd, buf.data(), sizeof(buf));
        if (N < 0 && errno == EINTR)
            continue;
        if (N < 0 && errno == EAGAIN)
            return true;
        if (N <= 0) {
            closePad();
            return false;
        }
        for (ssize_t i = 0; i < N / sc<ssize_t>(sizeof(input_event)) && g_pad.fd >= 0; i++)
            padEvent(buf[i]);
    }
    return false;
}

int onPadReadable(int, uint32_t mask, void*) {
    if (mask & (WL_EVENT_HANGUP | WL_EVENT_ERROR)) {
        closePad();
        return 0;
    }
    if (drainPad() && !padDriving())
        padWatch(false);
    return 0;
}

bool hasBit(const std::vector<unsigned long>& bits, int n) {
    constexpr int W = sizeof(unsigned long) * 8;
    return sc<size_t>(n / W) < bits.size() && (bits[n / W] >> (n % W)) & 1UL;
}

bool openPad(const std::string& node) {
    const int FD = open(node.c_str(), O_RDONLY | O_NONBLOCK | O_CLOEXEC);
    if (FD < 0)
        return false;

    std::vector<unsigned long> abs((ABS_MAX + 1 + sizeof(unsigned long) * 8 - 1) / (sizeof(unsigned long) * 8));
    input_absinfo              x{}, y{}, slot{};
    clockid_t                  clock = CLOCK_MONOTONIC;
    const bool OK = ioctl(FD, EVIOCGBIT(EV_ABS, abs.size() * sizeof(unsigned long)), abs.data()) >= 0 && hasBit(abs, ABS_MT_SLOT) && hasBit(abs, ABS_MT_TRACKING_ID) &&
        hasBit(abs, ABS_MT_POSITION_X) && hasBit(abs, ABS_MT_POSITION_Y) && ioctl(FD, EVIOCGABS(ABS_MT_POSITION_X), &x) >= 0 && ioctl(FD, EVIOCGABS(ABS_MT_POSITION_Y), &y) >= 0 &&
        ioctl(FD, EVIOCGABS(ABS_MT_SLOT), &slot) >= 0 && x.resolution > 0 && y.resolution > 0 && slot.maximum >= 1 && slot.maximum < 64 && ioctl(FD, EVIOCSCLOCKID, &clock) >= 0;
    auto* source = OK ? wl_event_loop_add_fd(g_pCompositor->m_wlEventLoop, FD, 0, onPadReadable, nullptr) : nullptr;
    if (!source) {
        close(FD);
        return false;
    }

    g_pad        = {};
    g_pad.fd     = FD;
    g_pad.source = source;
    g_pad.node   = node;
    g_pad.slots.resize(slot.maximum + 1);
    g_pad.resX = x.resolution;
    g_pad.resY = y.resolution;
    return true;
}

std::vector<std::string> padNodes() {
    std::vector<std::string> nodes;
    if (g_pad.fd >= 0)
        nodes.push_back(g_pad.node);
    for (const auto& p : g_pInputManager->m_pointers) {
        if (!p || !p->m_isTouchpad || p->isVirtual())
            continue;
        const auto  AQ   = p->aq();
        auto* const DEV  = AQ ? AQ->getLibinputHandle() : nullptr;
        const char* NAME = DEV ? libinput_device_get_sysname(DEV) : nullptr;
        if (NAME && std::ranges::find(nodes, std::string{"/dev/input/"} + NAME) == nodes.end())
            nodes.push_back(std::string{"/dev/input/"} + NAME);
    }
    return nodes;
}

bool padBegin() {
    for (const auto& node : padNodes()) {
        if (g_pad.node != node) {
            closePad();
            if (!openPad(node))
                continue;
        }
        if (!drainPad())
            continue;
        if (!resyncPad()) {
            closePad();
            continue;
        }
        if (g_pad.last.size() >= 2) {
            padWatch(true);
            return true;
        }
    }
    return false;
}

void onBegin(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureBegin& e) {
    const auto ORIGINAL = reinterpret_cast<Begin>(g_beginHook->m_original);

    const auto MON    = Desktop::focusState()->monitor();
    const auto ACTIVE = MON ? MON->m_activeWorkspace : nullptr;
    const bool CAUGHT = springRunning(ACTIVE);
    const bool RUBBER = CAUGHT && tracked(ACTIVE)->rubber;

    ORIGINAL(self, e);

    g_swipe = {};
    padWatch(false);
    if (!g_enabled->value() || !self->m_sessionID || !g_pUnifiedWorkspaceSwipe || self->m_sessionID != g_pUnifiedWorkspaceSwipe->sessionID())
        return;

    auto&      uni   = *g_pUnifiedWorkspaceSwipe;
    const auto BEGIN = uni.m_workspaceBegin;
    const auto UMON  = uni.m_monitor.lock();
    if (!BEGIN || !UMON || !BEGIN->m_renderOffset)
        return;

    g_swipe.active  = true;
    g_swipe.session = self->m_sessionID;
    g_swipe.evdev   = padBegin();

    if (!CAUGHT || BEGIN != ACTIVE)
        return;

    const bool   VERTICAL = verticalStyle(BEGIN);
    const double PAGE     = pageSize(UMON, VERTICAL);
    const double D        = swipeDistance();
    const double OFFSET   = axis(BEGIN->m_renderOffset->value(), VERTICAL);
    const double SHOWN    = RUBBER ? unrubber(OFFSET, PAGE) : OFFSET;
    const double RAW      = -SHOWN / PAGE * D;
    if (std::abs(RAW) < 1e-3)
        return;

    g_swipe.raw        = RAW;
    g_swipe.caught     = true;
    g_swipe.caughtSign = sign(RAW);
    uni.m_delta        = RAW;
}

void onUpdate(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureUpdate& e) {
    const auto ORIGINAL = reinterpret_cast<Update>(g_updateHook->m_original);

    if (!g_enabled->value() || !sessionMatches(self) || !e.swipe) {
        g_swipe.active = g_swipe.active && g_enabled->value() && sessionMatches(self);
        ORIGINAL(self, e);
        return;
    }

    const double INVERT = inverted() ? -1.0 : 1.0;
    if (g_swipe.evdev && g_pad.fd >= 0) {
        const IPointer::SSwipeUpdateEvent UNIT_X{.delta = {1.0, 0.0}};
        const IPointer::SSwipeUpdateEvent UNIT_Y{.delta = {0.0, 1.0}};
        const auto UNIT = [&](const IPointer::SSwipeUpdateEvent& u) {
            return self->distance(ITrackpadGesture::STrackpadGestureUpdate{.swipe = &u, .direction = e.direction, .scale = e.scale}) * INVERT;
        };
        g_swipe.gain    = Vector2D{UNIT(UNIT_X), UNIT(UNIT_Y)};
        g_swipe.fingers = e.swipe->fingers;
        return;
    }

    drive(self->distance(e) * INVERT, e.swipe->timeMs * 1000U);
}

void onEnd(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureEnd& e) {
    const auto ORIGINAL = reinterpret_cast<End>(g_endHook->m_original);

    if (padDriving())
        drainPad();
    padWatch(false);

    if (!g_enabled->value() || !sessionMatches(self)) {
        g_swipe = {};
        ORIGINAL(self, e);
        return;
    }

    auto&      uni   = *g_pUnifiedWorkspaceSwipe;
    const auto MON   = uni.m_monitor.lock();
    const auto BEGIN = uni.m_workspaceBegin;
    if (!MON || !BEGIN || !BEGIN->m_renderOffset) {
        g_swipe = {};
        ORIGINAL(self, e);
        return;
    }

    PHLWORKSPACE neighbor;
    for (const auto& p : uni.m_participants) {
        if (const auto WS = p.workspace.lock(); WS && WS != BEGIN)
            neighbor = WS;
    }

    const bool     VERTICAL = verticalStyle(BEGIN);
    const double   PAGE     = pageSize(MON, VERTICAL);
    const double   D        = swipeDistance();
    const Vector2D FROM     = BEGIN->m_renderOffset->value();
    const double   OFFSET   = axis(FROM, VERTICAL);
    const double   PROGRESS = -OFFSET / PAGE;
    const uint32_t LAST     = g_swipe.samples.empty() ? 0 : g_swipe.samples.back().time;
    const uint32_t END_TIME = e.swipe && std::abs(sc<int64_t>(sc<int32_t>(e.swipe->timeMs * 1000U - LAST))) < 1000000 ? e.swipe->timeMs * 1000U : LAST;
    const double   FINGER_V = std::clamp(releaseVelocity(END_TIME) / D, -MAX_PAGES_PER_S, MAX_PAGES_PER_S);

    double slope = 1.0;
    if (g_swipe.edge)
        slope = rubberSlope(g_swipe.raw / D * PAGE, PAGE);
    else if (g_swipe.beyond)
        slope = rubberSlope((std::abs(g_swipe.raw) - D) / D * PAGE, PAGE);
    const double PAGES_V   = FINGER_V * slope;
    const double CONTENT_V = -PAGES_V * PAGE;

    const double PROJECTED = PROGRESS + PAGES_V * std::max<double>(g_projection->value(), 0.0);
    const int    SIDE      = sign(uni.m_delta);
    const bool   SAME_SIDE = sign(PROJECTED) == SIDE || (std::abs(PROGRESS) < FLOOR_PROGRESS && sign(PAGES_V) == SIDE);
    const bool   FLICK     = sign(PAGES_V) == SIDE && std::abs(PAGES_V) >= (g_swipe.evdev ? FLICK_MM_S / pageMm() : FLICK_SPEED);
    const bool   COMMIT    = !g_swipe.edge && SIDE != 0 && ((std::abs(PROJECTED) > 0.5 && SAME_SIDE) || FLICK);
    const bool   RUBBER    = g_swipe.edge;

    if (COMMIT)
        uni.m_delta = SIDE * D;
    else if (g_swipe.edge || SIDE == 0 || D * cancelRatio() <= 2.0)
        uni.m_delta = 0;
    else
        uni.m_delta = SIDE * 2.0;
    uni.m_avgSpeed = 0;

    g_swipe = {};
    ORIGINAL(self, e);

    if (uni.isGestureInProgress() || !MON->m_enabled || BEGIN->m_monitor.lock() != MON || !MON->m_activeWorkspace)
        return;

    const auto     ACTIVE  = MON->m_activeWorkspace;
    const Vector2D GOAL    = BEGIN->m_renderOffset->goal();
    const double   SETTLE  = capVelocity(axis(GOAL - FROM, VERTICAL), CONTENT_V, (ACTIVE != BEGIN ? PAGE_OVERSHOOT : HOME_OVERSHOOT) * PAGE);
    if (ACTIVE != BEGIN) {
        applySpring(BEGIN, FROM, SETTLE, VERTICAL, false);
        applySpring(ACTIVE, FROM - GOAL, SETTLE, VERTICAL, false);
        return;
    }

    applySpring(BEGIN, FROM, SETTLE, VERTICAL, RUBBER);
    if (neighbor && neighbor != BEGIN && neighbor->m_renderOffset && neighbor->m_renderOffset->isBeingAnimated())
        applySpring(neighbor, FROM + neighbor->m_renderOffset->goal(), SETTLE, VERTICAL, false);
}

bool workspaceMoving(const PHLMONITOR& mon) {
    if (g_pUnifiedWorkspaceSwipe && g_pUnifiedWorkspaceSwipe->isGestureInProgress() && g_pUnifiedWorkspaceSwipe->m_monitor.lock() == mon)
        return true;
    for (const auto& ws : State::Workspace::state()->workspaces()) {
        if (ws->m_monitor.lock() != mon)
            continue;
        if ((ws->m_renderOffset && ws->m_renderOffset->isBeingAnimated()) || (ws->m_alpha && ws->m_alpha->isBeingAnimated()))
            return true;
    }
    return false;
}

CFunctionHook* hookMember(const std::string& owner, const std::string& name, void* dest) {
    const std::string wanted = owner + "::" + name + "(";
    const std::string mangled = "_ZN" + std::to_string(owner.size()) + owner + std::to_string(name.size()) + name + "E";
    void*             found  = nullptr;
    for (const auto& f : HyprlandAPI::findFunctionsByName(PHANDLE, name)) {
        if (!f.signature.starts_with(mangled))
            continue;
        if (found)
            throw std::runtime_error("[mars-swipe] " + wanted + " is ambiguous");
        found = f.address;
    }
    if (!found)
        throw std::runtime_error("[mars-swipe] " + wanted + " not found");
    return HyprlandAPI::createFunctionHook(PHANDLE, found, dest);
}

void releaseTracked() {
    for (auto& t : g_tracked) {
        restoreConfig(t);
        if (!t.var.expired())
            t.var->setCallbackOnEnd(nullptr);
    }
    g_tracked.clear();
}

}

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()}) {
        HyprlandAPI::addNotification(PHANDLE, "[mars-swipe] built for a different Hyprland, run: make -C ~/stow/src/mars-swipe install", CHyprColor{1.0, 0.2, 0.2, 1.0},
                                     8000);
        throw std::runtime_error("[mars-swipe] version mismatch");
    }

    using namespace Config::Values;
    g_enabled      = makeShared<CBoolValue>("plugin:mars_swipe:enabled", "follow the fingers and settle workspace swipes with a spring", true);
    g_response     = makeShared<CFloatValue>("plugin:mars_swipe:response", "spring response in seconds", 0.32F, SFloatValueOptions{.min = 0.05F, .max = 2.F});
    g_dampingRatio = makeShared<CFloatValue>("plugin:mars_swipe:damping_ratio", "spring damping ratio, 1 = no overshoot", 0.83F, SFloatValueOptions{.min = 0.1F, .max = 3.F});
    g_projection   = makeShared<CFloatValue>("plugin:mars_swipe:projection", "seconds of release velocity added before deciding to switch", 0.15F,
                                             SFloatValueOptions{.min = 0.F, .max = 1.F});
    g_stretch      = makeShared<CFloatValue>("plugin:mars_swipe:stretch", "farthest a swipe can pull past its end, as a share of the screen", 0.05F,
                                             SFloatValueOptions{.min = 0.01F, .max = 1.F});
    g_pageMm       = makeShared<CFloatValue>("plugin:mars_swipe:page_mm", "finger travel in mm that moves one whole workspace", DEFAULT_PAGE_MM,
                                             SFloatValueOptions{.min = 10.F, .max = 300.F});
    for (const auto& v : std::array<SP<Config::Values::IValue>, 6>{g_enabled, g_response, g_dampingRatio, g_projection, g_stretch, g_pageMm})
        HyprlandAPI::addConfigValueV2(PHANDLE, v);

    g_beginHook  = hookMember("CWorkspaceSwipeGesture", "begin", reinterpret_cast<void*>(&onBegin));
    g_updateHook = hookMember("CWorkspaceSwipeGesture", "update", reinterpret_cast<void*>(&onUpdate));
    g_endHook    = hookMember("CWorkspaceSwipeGesture", "end", reinterpret_cast<void*>(&onEnd));

    if (!g_beginHook->hook() || !g_updateHook->hook() || !g_endHook->hook()) {
        for (auto* h : {g_beginHook, g_updateHook, g_endHook})
            HyprlandAPI::removeFunctionHook(PHANDLE, h);
        throw std::runtime_error("[mars-swipe] hooking failed");
    }

    g_renderListener = Event::bus()->m_events.render.pre.listen([](PHLMONITOR mon) {
        if (mon && workspaceMoving(mon))
            g_pHyprRenderer->damageMonitor(mon);
    });

    return {"mars-swipe", "workspace swipes follow the fingers and settle with a spring", "marsian", "0.1"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    g_renderListener.reset();
    g_swipe = {};
    closePad();
    releaseTracked();
}
