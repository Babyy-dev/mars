// mars-resize: holding windows' animations in a group until their apps have drawn.
#include "hold.hpp"

namespace mars_resize {

    // One window in a waiting group, with the animation configs Hyprland gave it.
    struct SMember {
        PHLWINDOWREF   window;
        WP<AnimConfig> posConfig  = {};
        WP<AnimConfig> sizeConfig = {};
        SP<AnimConfig> heldPos    = {};
        SP<AnimConfig> heldSize   = {};
        bool           resized    = false; // waits for the app's new layout
        bool           ready      = true;
    };

    struct SGroup {
        std::vector<SMember> members;
        Clock::time_point    start;
        SP<CEventLoopTimer>  timer;
    };

    std::optional<SGroup>     g_group; // the layout change waiting for its apps

    SMember* memberOf(const PHLWINDOW& w) {
        if (!g_group)
            return nullptr;
        const auto IT = std::ranges::find_if(g_group->members, [&](const SMember& m) { return m.window.lock() == w; });
        return IT == g_group->members.end() ? nullptr : &*IT;
    }

    bool held(const PHLWINDOW& w) {
        return memberOf(w) != nullptr;
    }

    // whether Hyprland animates this property at all (animations off: it warps, so do we)
    bool animates(const PHLANIMVAR<Vector2D>& var) {
        const auto CONFIG = var->getConfig().lock();
        const auto VALUES = CONFIG ? CONFIG->pValues.lock() : nullptr;
        return VALUES && VALUES->internalEnabled != 0;
    }

    // A copy of the animation's config at a speed that never advances it; null when it isn't animating.
    SP<AnimConfig> hold(PHLANIMVAR<Vector2D>& var, WP<AnimConfig>& original) {
        if (!var->isBeingAnimated() || !animates(var))
            return nullptr;
        const auto ORIGINAL = var->getConfig().lock();
        const auto VALUES   = ORIGINAL->pValues.lock();
        auto       h        = makeShared<AnimConfig>();
        h->overridden       = true;
        h->internalBezier   = "default"; // a spring would move at its own pace, whatever the speed
        h->internalStyle    = VALUES->internalStyle;
        h->internalEnabled  = 1;
        h->internalSpeed    = 1e9F;
        h->pValues          = h;
        original            = ORIGINAL;
        var->setConfig(h);
        return h;
    }

    // Hyprland's config back, the timer restarted: it moves from where it was held
    void letGo(PHLANIMVAR<Vector2D>& var, const WP<AnimConfig>& original, const SP<AnimConfig>& h) {
        if (!h || var->getConfig().lock() != h)
            return;
        if (const auto O = original.lock()) {
            var->setConfig(O);
            if (var->isBeingAnimated())
                var->onAnimationBegin();
        } else
            var->warp();
    }

    void release(const char* why) {
        if (!g_group)
            return;
        auto group = std::move(*g_group);
        g_group.reset();
        if (group.timer) {
            group.timer->cancel();
            g_pEventLoopManager->removeTimer(group.timer);
        }
        for (auto& m : group.members) {
            const auto W = m.window.lock();
            if (!W)
                continue;
            letGo(W->positionAnimation(), m.posConfig, m.heldPos);
            letGo(W->sizeAnimation(), m.sizeConfig, m.heldSize);
            if (m.resized)
                debugEvent("moving", W, std::format("{:.0f}ms {}", msSince(group.start), why));
            g_pHyprRenderer->damageWindow(W);
        }
    }

    void maybeRelease() {
        if (!g_group)
            return;
        for (const auto& m : g_group->members)
            if (!m.ready && !m.window.expired())
                return;
        // not from inside a signal: release drops listeners
        g_releaseLater = g_pEventLoopManager->doLaterLock([] { release("drawn"); });
    }

    // the app has drawn its new layout, or its window has stopped waiting for one
    void markReady(const PHLWINDOW& w) {
        if (auto* m = memberOf(w)) {
            m->ready = true;
            maybeRelease();
        }
    }

    // w waits with the group; `resized`: until markReady
    void join(const PHLWINDOW& w, bool resized) {
        auto* m = memberOf(w);
        if (!m)
            m = &g_group->members.emplace_back(SMember{.window = w});
        if (!m->heldPos || w->positionAnimation()->getConfig().lock() != m->heldPos)
            m->heldPos = hold(w->positionAnimation(), m->posConfig);
        if (!m->heldSize || w->sizeAnimation()->getConfig().lock() != m->heldSize)
            m->heldSize = hold(w->sizeAnimation(), m->sizeConfig);
        if (resized) {
            m->resized = true;
            m->ready   = false;
        }
    }

    void startGroup() {
        g_group.emplace();
        g_group->start = Clock::now();
        g_group->timer = makeShared<CEventLoopTimer>(
            std::chrono::duration_cast<Time::steady_dur>(std::chrono::duration<double, std::milli>(cfg.wait->value())),
            [](SP<CEventLoopTimer>, void*) { release("timeout"); }, nullptr);
        g_pEventLoopManager->addTimer(g_group->timer);
        // the windows already moved this turn wait with it
        for (const auto& ref : g_tick)
            if (const auto W = ref.lock())
                join(W, false);
    }

    // w got a box this turn; `waits` holds it (and its group) for its app, `free` lets it join a group
    void onNewBox(const PHLWINDOW& w, bool waits, bool free) {
        if (free && std::ranges::find(g_tick, w) == g_tick.end())
            g_tick.push_back(w);
        if (!g_tickEnd)
            g_tickEnd = g_pEventLoopManager->doLaterLock([] {
                g_tick.clear();
                g_tickEnd.reset();
                maybeRelease();
            });
        if (waits && !g_group && !g_arrival)
            startGroup();
        if (g_group && (free || waits))
            join(w, waits);
    }

    // A window opening or closing moves at once, and so does the room the others make for it:
    // held, they would make it after the window has arrived (or leave a hole where it was).
    // Theirs show their frame on screen until their apps draw the new layout.
    void onArrival() {
        g_arrival = true;
        if (!g_arrivalEnd)
            g_arrivalEnd = g_pEventLoopManager->doLaterLock([] {
                g_arrival = false;
                g_arrivalEnd.reset();
            });
        if (g_group)
            g_releaseLater = g_pEventLoopManager->doLaterLock([] { release("arrival"); });
    }

    void listenForArrivals() {
        g_opened = Event::bus()->m_events.window.open.listen([](PHLWINDOW) { onArrival(); });
        g_closed = Event::bus()->m_events.window.close.listen([](PHLWINDOW) { onArrival(); });
    }

} // namespace mars_resize
