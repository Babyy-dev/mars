// The spring that settles a swipe: its shape, the velocity cap, applying it to a workspace offset and handing configs back.
#include "spring.hpp"
#include "mars_hypr/spring.hpp"

namespace mars_swipe {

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

mars_hypr::SSpring springShape() {
    return mars_hypr::springOf(g_response->value(), g_dampingRatio->value());
}

double capVelocity(double distancePx, double velocityPx, double limitPx) {
    const double REMAINING = std::abs(distancePx);
    if (REMAINING < 0.5)
        return velocityPx;
    const auto   SHAPE = springShape();
    const double LIMIT = limitPx + mars_hypr::overshoot(REMAINING, 0.0, SHAPE);
    return mars_hypr::capSpeed(REMAINING, velocityPx * sign(distancePx), LIMIT, SHAPE) * sign(distancePx);
}

std::string configName(const SP<SAnimationPropertyConfig>& cfg) {
    for (const char* name : {"workspacesIn", "workspacesOut", "workspaces"}) {
        if (Config::animationTree()->getAnimationPropertyConfig(name) == cfg)
            return name;
    }
    return {};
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

    const auto cfg = mars_hypr::springConfig(VALUES, SPRING_CURVE);

    mars_hypr::registerSpring(SPRING_NAME, springShape(), std::abs(DIST));
    mars_hypr::startSpring(*var, from, GOAL, cfg, sc<float>(std::clamp(velocityPx / DIST, -MAX_PROGRESS_V, MAX_PROGRESS_V)));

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

void releaseTracked() {
    for (auto& t : g_tracked) {
        restoreConfig(t);
        if (!t.var.expired())
            t.var->setCallbackOnEnd(nullptr);
    }
    g_tracked.clear();
}

}
