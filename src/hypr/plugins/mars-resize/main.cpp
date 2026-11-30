// mars-resize: a window that changes size holds still until its app has drawn its new
// layout, then moves there with that one frame scaled to its box.
//
// Hyprland moves the box over ~0.5 s and draws the app's latest buffer at that buffer's own
// size: cropped, or with an empty strip, until the new layout pops in. Here:
//   - Every window given a new size in one layout change (one event-loop turn) waits as a
//     group, as sway's transactions do, until each app has drawn its new layout (or `wait`
//     ms). Their animations are held with a copy of their config that never advances, so the
//     goal, and the size Hyprland sends the app, stay Hyprland's. A change that opens or
//     closes a window isn't held: the room is made as the window arrives or leaves.
//   - A frame at a new size counts once it shows the app's new layout: some apps first draw
//     the old content at the new size, which would flash. A frame that still looks like the
//     old layout counts after 50 ms, or 250 ms for a window seen drawing such frames.
//   - While a box moves, a window transformer hides the app's surfaces and draws one frame in
//     their place, at the window's own opacity, so blur and translucency stay as they are.
//     That frame is the app's latest layout, scaled to the box; a key repeat that resizes it
//     again shows the next one the same way. Never two frames at once.
//   - Where a frame has a band of one flat colour across its whole height (or width) that can
//     take the difference, that band alone is narrowed or widened and the rest stays 1:1.
//     Anything less than flat is never cut: it is scaled.
//
// Cost model:
//   idle      a hook on setBox (a window check and a size comparison per call), and a flag set
//             when a window opens or closes; no timers, no buffers
//   resizing  per frame of the move (~0.5 s): one shader pass when a flat band moves; per commit
//             of the app, one offscreen draw of its surfaces, and a downscaled readback
//             (<= 640x400) when the size changed or a flat band has to be found again. One
//             monitor-sized buffer per resizing window, one shared, one more for a moving band;
//             all freed when the last window settles.

#include "morph.hpp"
#include "bands.hpp"
#include "hold.hpp"
#include "mars_hypr/hooks.hpp"
#include "mars_hypr/version.hpp"

namespace mars_resize {

    CFunctionHook* g_setBoxHook = nullptr;

    bool draggedByHand(const PHLWINDOW& w) {
        const auto& DRAG = g_layoutManager->dragController();
        return DRAG && DRAG->target() && DRAG->target() == w->layoutTarget();
    }

    bool eligible(const PHLWINDOW& w) {
        const auto M = w->m_monitor.lock();
        return M && M->m_transform == WL_OUTPUT_TRANSFORM_NORMAL && w->mapped() && !w->isHidden() && !w->backend().isX11() && !w->presentation().animatingIn() &&
            !draggedByHand(w) && g_pHyprRenderer->shouldRenderWindow(w) && w->wlSurface() && animates(w->sizeAnimation());
    }

    using SetBoxFn = void (*)(void*, const CBox&);

    void hkSetBox(void* self, const CBox& box) {
        auto*      geo    = static_cast<Desktop::View::CGeometricMovableAnimated*>(self);
        auto*      raw    = cfg.enabled->value() ? dynamic_cast<Desktop::View::CWindow*>(geo) : nullptr;
        const auto W      = raw ? raw->m_self.lock() : nullptr;
        const bool OK     = W && eligible(W);
        const auto WAS    = OK ? W->size(Geo::GEOMETRIC_GOAL) : Vector2D{};
        const bool RESIZE = OK && (std::abs(WAS.x - box.w) >= 1 || std::abs(WAS.y - box.h) >= 1);
        SMorph*    known  = OK ? morphOf(W) : nullptr;
        SMorph*    morph  = RESIZE ? known : nullptr;
        const auto FROM   = OK ? W->sizeAnimation()->value() : Vector2D{};
        SFrame     old; // the frame on screen, before the app hears of its new size
        const bool FRESH = RESIZE && !morph && capture(W, W->m_monitor.lock(), old);

        reinterpret_cast<SetBoxFn>(g_setBoxHook->m_original)(self, box);

        if (!OK || !(W->sizeAnimation()->isBeingAnimated() || W->positionAnimation()->isBeingAnimated())) {
            recycle(old.fb, !g_morphs.empty());
            return;
        }
        bool waits = false;
        if (morph) {
            retarget(*morph, W, box.size());
            waits = held(W); // still held: it waits again, for this size
        } else if (FRESH && W->sizeAnimation()->isBeingAnimated()) {
            begin(W, std::move(old), FROM, box.size());
            waits = true;
        } else
            recycle(old.fb, !g_morphs.empty());
        // a window already on its way is not stopped to wait for others
        onNewBox(W, waits, !(known && !held(W)));
    }

} // namespace mars_resize

using namespace mars_resize;

// ---------------------------------------------------------------- plugin

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    mars_hypr::requireSameHyprland("mars-resize");

    using namespace Config::Values;
    cfg.enabled = makeShared<CBoolValue>("plugin:mars_resize:enabled", "a resized window waits for its app's new layout, then moves with it", true);
    cfg.bands   = makeShared<CBoolValue>("plugin:mars_resize:bands", "narrow or widen a flat band instead of scaling, where a frame has one", true);
    cfg.wait    = makeShared<CFloatValue>("plugin:mars_resize:wait", "longest hold for an app's new layout, ms", 150.F, SFloatValueOptions{.min = 0.F, .max = 1000.F});
    cfg.debug   = makeShared<CBoolValue>("plugin:mars_resize:debug", "socket2 marsresize>> events for each resize", false);
    for (const auto& v : std::initializer_list<SP<IValue>>{cfg.enabled, cfg.bands, cfg.wait, cfg.debug})
        HyprlandAPI::addConfigValueV2(PHANDLE, v);

    listenForArrivals();
    g_setBoxHook = mars_hypr::hookOrThrow(PHANDLE, "mars-resize", "setBox", "Desktop::View::CGeometricMovableAnimated::setBox(", reinterpret_cast<void*>(&hkSetBox));

    // compiled now, not in the middle of the first resize
    g_pHyprOpenGL->makeEGLCurrent();
    ensureShader();

    return {"mars-resize", "resized windows wait for their app's new layout, then move with it as one image", "marsian", "0.6"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    g_opened.reset();
    g_closed.reset();
    g_tickEnd.reset();
    g_arrivalEnd.reset();
    g_releaseLater.reset();
    release("unload");
    g_tick.clear();

    g_pHyprOpenGL->makeEGLCurrent();
    // the transformers' code is about to go: every one leaves its window first
    for (auto& m : g_morphs)
        finish(*m, "unload");
    g_morphs.clear();
    g_preChecks.reset();
    g_stage.reset();
    g_unsubscribe.reset();
    g_small.reset();
    g_scratch = {};
    g_staleDrawers.clear();
    g_pool.clear();
    if (g_shader) {
        g_shader->destroy();
        g_shader.reset();
    }
}
