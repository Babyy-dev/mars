// Follows the fingers: turns finger travel into workspace preview offsets and measures the release velocity.
#include "drive.hpp"

namespace mars_swipe {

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

}
