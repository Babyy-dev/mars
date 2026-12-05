// Placeholder card state: the cards, their animation and the frame listener that repaints them.
#include "cards.hpp"
#include "hooks.hpp"
#include "reserve.hpp"

namespace mars_hyprskeleton {

void damageCard(const SCard& c) {
    if (c.box.empty())
        return;
    CBox b = c.box.copy().expand(std::ceil(c.box.w * 0.02) + 4);
    if (const auto WS = c.workspace.lock(); WS && WS->m_renderOffset)
        b.translate(WS->m_renderOffset->value());
    g_pHyprRenderer->damageBox(b);
}

SPresence presence(const SCard& c, const Time::steady_tp& now) {
    static const double ARRIVE_MS = std::max(settleMs(FEEL_ENTER), settleMs(FEEL_FADE));
    const double        T         = sinceMs(c.bornAt, now);
    double              s         = FROM_SCALE + (1 - FROM_SCALE) * spring(FEEL_ENTER, T);
    double              a         = std::clamp(spring(FEEL_FADE, T), 0.0, 1.0);
    if (T >= ARRIVE_MS) {
        s = 1;
        a = 1;
    }
    if (c.leaveAt) {
        const double OUT = sinceMs(*c.leaveAt, now);
        const double T0  = sinceMs(c.bornAt, *c.leaveAt);
        const double S0  = T0 >= ARRIVE_MS ? 1 : FROM_SCALE + (1 - FROM_SCALE) * spring(FEEL_ENTER, T0);
        const double A0  = T0 >= ARRIVE_MS ? 1 : std::clamp(spring(FEEL_FADE, T0), 0.0, 1.0);
        s                = S0 + (FROM_SCALE - S0) * spring(FEEL_LEAVE, OUT);
        a                = OUT > LEAVE_LIMIT_MS ? 0 : A0 * (1 - std::clamp(spring(FEEL_FADE, OUT), 0.0, 1.0));
    }
    return {s, a};
}

double handoffAlpha(const SCard& c) {
    if (!c.claimed)
        return 1;
    const auto W = c.handoff.lock();
    if (!W || !W->mapped())
        return 0;
    return std::clamp(1.0 - W->presentation().alphaValue(Desktop::View::WINDOW_ALPHA_FADE), 0.0, 1.0);
}

bool animating(const SCard& c, const Time::steady_tp& now) {
    static const double ARRIVE_MS  = std::max(settleMs(FEEL_ENTER), settleMs(FEEL_FADE));
    static const double CAPTION_MS = settleMs(FEEL_FADE);
    if (c.leaveAt || c.claimed || c.focus->isBeingAnimated())
        return true;
    if (sinceMs(c.bornAt, now) < ARRIVE_MS)
        return true;
    return !c.caption.empty() && sinceMs(c.captionAt, now) < CAPTION_MS;
}

bool finished(const SCard& c, const Time::steady_tp& now) {
    if (c.claimed)
        return handoffAlpha(c) <= 0;
    return c.leaveAt && (sinceMs(*c.leaveAt, now) > LEAVE_LIMIT_MS && sinceMs(*c.leaveAt, now) > settleMs(FEEL_LEAVE));
}

SP<SCard> cardFor(const std::string& token) {
    for (const auto& c : g_cards)
        if (c->token == token && !c->leaveAt && !c->claimed)
            return c;
    return nullptr;
}

void startLeaving(const SP<SCard>& card) {
    if (!card || card->leaveAt || card->claimed)
        return;
    card->leaveAt = Time::steadyNow();
    ensureStageListener();
    damageCard(*card);
}

void liftOpenStyle(const SCard& c) {
    if (const auto W = c.claimed ? c.handoff.lock() : nullptr)
        W->m_ruleApplicator->animationStyle().unset(Desktop::Types::PRIORITY_SET_PROP);
}

void dropCard(const SP<SCard>& card) {
    if (!card)
        return;
    damageCard(*card);
    std::erase(g_cards, card);
}

bool handingOff() {
    return std::ranges::any_of(g_cards, [](const auto& c) { return c->claimed; });
}

void afterFrame() {
    const auto NOW = Time::steadyNow();
    bool       any = false;
    for (const auto& c : g_cards) {
        if (animating(*c, NOW)) {
            damageCard(*c);
            c->settledFrameOwed = true;
            any                 = true;
        } else if (c->settledFrameOwed) {
            damageCard(*c);
            c->settledFrameOwed = false;
        }
    }
    const auto BEFORE = g_cards.size();
    std::erase_if(g_cards, [&](const SP<SCard>& c) {
        if (!finished(*c, NOW))
            return false;
        liftOpenStyle(*c);
        return true;
    });
    if (g_cards.size() != BEFORE)
        setHooks(!g_cards.empty(), placedAny());
    if (!any)
        g_tidy = g_pEventLoopManager->doLaterLock([] {
            const auto NOW = Time::steadyNow();
            if (std::ranges::none_of(g_cards, [&](const auto& c) { return animating(*c, NOW) || c->settledFrameOwed; }))
                g_stageListener.reset();
            if (g_cards.empty()) {
                setHook(g_renderWindowsHook, false);
                setHook(g_renderFadeoutsHook, false);
            }
            if (!handingOff())
                setHook(g_borderDrawHook, false);
            if (!placedAny()) {
                setHook(g_commitWindowHook, false);
                setHook(g_predictSizeHook, false);
                setHook(g_readRulesHook, false);
            }
        });
}

void ensureStageListener() {
    if (!g_stageListener)
        g_stageListener = Event::bus()->m_events.render.stage.listen([](const Event::SRenderStageEvent& e) {
            if (e.stage == RENDER_POST)
                afterFrame();
        });
    for (const auto& c : g_cards)
        damageCard(*c);
}

}
