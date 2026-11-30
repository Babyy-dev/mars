// mars-resize: the morph of a resizing window: the transformer, taking the latest frame each render, and ending it.
#include "morph.hpp"
#include "bands.hpp"
#include "hold.hpp"

namespace mars_resize {

    class CMorphTransformer : public Render::IWindowTransformer {
      public:
        explicit CMorphTransformer(SMorph* morph) : m_morph(morph) {}

        // the window owns this and can go first: its morph must not keep a dangling pointer
        ~CMorphTransformer() override {
            if (m_morph)
                m_morph->transformer = nullptr;
        }

        SMorph* m_morph = nullptr; // null once the morph is over

        bool    active() const override {
            return m_morph;
        }
        bool allocatesOutputBuffer() const override {
            return false;
        }

        // The app's surfaces still get drawn into the window's buffer, invisibly. `rd` lives on
        // renderWindow's stack, and Hyprland skips the amend that gives its alpha back for
        // snapshots and standalone renders (screenshare): nothing of an earlier call is kept.
        // Those renders skip transformers too, so they keep the app's own surfaces: only a
        // monitor's own frame (its projection) hides them.
        void preWindowRender(RenderCtx& ctx, CSurfacePassElement::SRenderData* rd) override {
            m_draw   = false;
            m_hidden = nullptr;
            if (!rd || !m_morph || !m_morph->shownOk || ctx.m_renderingSnapshot || ctx.m_data.projectionType != RPT_MONITOR)
                return;
            const auto MON = rd->pMonitor.lock();
            if (!MON || MON != m_morph->monitor.lock())
                return;
            m_box        = CBox{rd->pos - MON->m_position, {rd->w, rd->h}}.scale(MON->m_scale).round();
            m_alpha      = rd->alpha * rd->fadeAlpha;
            m_round      = rd->dontRound ? 0 : std::max(rd->rounding - 1, 0);
            m_power      = rd->dontRound ? 2.F : rd->roundingPower;
            m_draw       = true;
            m_hidden     = rd;
            m_savedAlpha = rd->alpha;
            rd->alpha    = 0.F;
        }

        // popups are drawn later from the same data: give it its alpha back
        void amendTransformedRenderData(RenderCtx&, const CBox&, SMotionBlurData*, const Render::SWindowRenderPresentation&) override {
            if (m_hidden)
                m_hidden->alpha = m_savedAlpha;
            m_hidden = nullptr;
        }

        // first call: the window's content buffer; a second one (blur on) is the blur matte,
        // already white over the whole box
        SWindowTransformBuffer transform(RenderCtx& ctx, const SWindowTransformBuffer& in, const SWindowTransformContext& context) override {
            if (!m_draw || !m_morph || !m_morph->shown || context.standalone || context.renderingSnapshot)
                return in;
            m_draw                         = false;
            auto& rd                       = ctx.m_data;
            rd.primarySurfaceUVTopLeft     = Vector2D{0, 0};
            rd.primarySurfaceUVBottomRight = m_morph->shownSize / m_morph->shown->m_size;
            CTexPassElement::SRenderData data;
            data.tex           = m_morph->shown->getTexture();
            data.box           = m_box.copy().translate(-in.box.pos());
            data.a             = m_alpha;
            data.round         = m_round;
            data.roundingPower = m_power;
            data.allowCustomUV = true;
            g_pHyprRenderer->draw(ctx, data, CRegion{data.box});
            rd.primarySurfaceUVTopLeft = rd.primarySurfaceUVBottomRight = Vector2D{-1, -1};
            return in;
        }

      private:
        bool                              m_draw = false;
        CBox                              m_box;
        float                             m_alpha = 1, m_power = 2, m_savedAlpha = 1;
        int                               m_round  = 0;
        CSurfacePassElement::SRenderData* m_hidden = nullptr;
    };

    SMorph* morphOf(const PHLWINDOW& w) {
        for (auto& m : g_morphs)
            if (m->transformer && m->window.lock() == w)
                return m.get();
        return nullptr;
    }

    // what the transformer draws this frame: cur scaled to the box, or with its flat bands moved
    void present(SMorph& m, const PHLWINDOW& w, const PHLMONITOR& mon, const Vector2D& boxPx) {
        m.shown     = m.cur.fb;
        m.shownSize = m.cur.size;
        m.shownOk   = m.cur.fb && m.cur.size.x > 0;
        if (!m.shownOk || same(m.cur.size, boxPx) || !cfg.bands->value())
            return;

        if (!m.cur.bandsKnown)
            weigh(m.cur);
        std::array<Map, 2> maps;
        bool               moved[2];
        for (int ax = 0; ax < 2; ax++)
            maps[ax] = axisMap(ax ? m.cur.size.y : m.cur.size.x, ax ? boxPx.y : boxPx.x, m.cur.band[ax], &moved[ax]);
        const bool BANDED = (moved[0] || moved[1]) && drawBands(m.cur, m.banded, mon, boxPx, maps);
        if (BANDED) {
            m.shown     = m.banded;
            m.shownSize = boxPx;
        } else
            moved[0] = moved[1] = false; // a band that couldn't be drawn: scaled, like any other frame
        if (moved[0] != m.moved[0] || moved[1] != m.moved[1]) {
            m.moved[0] = moved[0];
            m.moved[1] = moved[1];
            debugEvent("band", w,
                       std::format("x {} {:.0f}px, y {} {:.0f}px", moved[0] ? "moves" : "scales", m.cur.band[0][1] - m.cur.band[0][0], moved[1] ? "moves" : "scales",
                                   m.cur.band[1][1] - m.cur.band[1][0]));
        }
    }

    // every surface of the window marks the morph dirty when it commits
    void watch(SMorph& m, const PHLWINDOW& w) {
        const auto S = surfaceOf(w);
        if (!S)
            return;
        std::erase_if(m.watched, [](const auto& e) { return e.first.expired(); });
        S->breadthfirst(
            [&m](SP<CWLSurfaceResource> s, const Vector2D&, void*) {
                if (std::ranges::any_of(m.watched, [&](const auto& e) { return e.first.lock() == s; }))
                    return;
                auto* morph = &m;
                m.watched.emplace_back(s, s->m_events.commit.listen([morph] { morph->dirty = true; }));
            },
            nullptr);
    }

    bool drawsStale(const PHLWINDOW& w) {
        return std::ranges::any_of(g_staleDrawers, [&](const PHLWINDOWREF& r) { return r.lock() == w; });
    }

    void learnDrawsStale(const PHLWINDOW& w) {
        std::erase_if(g_staleDrawers, [](const PHLWINDOWREF& r) { return r.expired(); });
        if (!drawsStale(w))
            g_staleDrawers.emplace_back(w);
    }

    // The app's latest commit, if any, becomes the frame on screen. A frame of a new size is taken
    // once it shows the app's new layout: some apps first draw the old content at the new size
    // (cropped, or with a blank rest), which matches the frame on screen where they overlap, and
    // draw the new layout after it. A new layout can look like the old one too (a terminal's text
    // barely reflows), and nothing in the pixels tells the two apart: a frame that still looks
    // like the old layout is believed FOLLOW_MS after the app first drew an unshown size, or
    // READY_MS once its window has been seen following such a frame with a different one of the
    // same size. Key repeats don't restart that clock.
    void takeLatest(SMorph& m, const PHLWINDOW& w, const PHLMONITOR& mon) {
        const bool BELIEVED = m.sizedAt && msSince(*m.sizedAt) > (drawsStale(w) ? READY_MS : FOLLOW_MS);
        if (BELIEVED)
            m.dirty = true;
        if (!m.dirty)
            return;
        m.dirty = false;
        watch(m, w);
        if (!capture(w, mon, g_scratch)) {
            m.dirty = true; // try again next frame
            return;
        }

        const bool RESIZED = !same(g_scratch.size, m.cur.size);
        double     diff    = 0;
        if (RESIZED) {
            if (!m.sizedAt)
                m.sizedAt = Clock::now();
            if (m.cur.luma.empty())
                weigh(m.cur);
            weigh(g_scratch);
            diff = overlapDiff(g_scratch, m.cur);
            if (diff <= NEW_LAYOUT && !BELIEVED) {
                m.refused = g_scratch.size;
                debugEvent("frame", w, std::format("{:.0f}ms {:.0f}x{:.0f} diff {:.2f} waits", msSince(m.start), g_scratch.size.x, g_scratch.size.y, diff));
                return;
            }
        }
        // a frame that looked like the old layout, followed by a different one of the same size
        // (refused first, or taken as the new layout just before)
        bool followed = RESIZED && diff > NEW_LAYOUT && same(g_scratch.size, m.refused);
        if (!RESIZED && m.believedAt && msSince(*m.believedAt) <= READY_MS && !drawsStale(w)) {
            weigh(g_scratch);
            followed = overlapDiff(g_scratch, m.cur) > NEW_LAYOUT;
        }
        if (followed && !drawsStale(w)) {
            learnDrawsStale(w);
            debugEvent("draws stale", w, std::format("{:.0f}x{:.0f}", g_scratch.size.x, g_scratch.size.y));
        }
        m.believedAt.reset();
        if (RESIZED && diff <= NEW_LAYOUT)
            m.believedAt = Clock::now();
        m.refused = {};
        m.sizedAt.reset();
        const bool HAD_BAND = m.cur.hasBand(), KNEW = m.cur.bandsKnown;
        std::swap(m.cur, g_scratch);
        // the same size with new content: a flat band it had may be gone; a frame that had none
        // is taken to have none still (it is scaled, which is always safe)
        if (!RESIZED && HAD_BAND)
            weigh(m.cur);
        else if (!RESIZED)
            m.cur.bandsKnown = KNEW;

        const auto GOAL = (m.goal * mon->m_scale).round();
        if (!m.arrived && (!same(m.cur.size, m.legFrom) || same(m.cur.size, GOAL))) {
            m.arrived = true;
            markReady(w);
            debugEvent("arrived", w, std::format("{:.0f}ms {:.0f}x{:.0f} {}", msSince(m.start), m.cur.size.x, m.cur.size.y, !RESIZED ? "same size" : diff > NEW_LAYOUT ? "drawn" : "looks the same"));
        }
    }

    // once per frame per monitor, before it renders
    void step(SMorph& m, const PHLWINDOW& w, const PHLMONITOR& mon) {
        const auto T0 = Clock::now();
        takeLatest(m, w, mon);
        present(m, w, mon, (w->sizeAnimation()->value() * mon->m_scale).round());
        m.frames++;
        m.costMs += msSince(T0);
    }


    void finish(SMorph& m, const char* why) {
        const auto W = m.window.lock();
        if (m.transformer)
            m.transformer->m_morph = nullptr;
        m.transformer = nullptr;
        m.watched.clear();
        m.shown.reset();
        recycle(m.cur.fb, true);
        recycle(m.banded, true);
        if (W) {
            W->effects().transformers()->removeInactive();
            g_pHyprRenderer->damageWindow(W);
            markReady(W); // its group stops waiting for it
            debugEvent("settled", W, std::format("{} {:.0f}ms {} frames {:.2f}ms/frame", why, msSince(m.start), m.frames, m.frames ? m.costMs / m.frames : 0.0));
        }
        m.window.reset();
    }

    void unsubscribeWhenIdle() {
        if (!g_morphs.empty() || g_unsubscribe)
            return;
        g_unsubscribe = g_pEventLoopManager->doLaterLock([] {
            g_unsubscribe.reset();
            if (!g_morphs.empty())
                return;
            g_preChecks.reset();
            g_stage.reset();
            g_small.reset();
            g_pixels  = {};
            g_scratch = {};
            g_pool.clear();
        });
    }

    // Every morph is checked on every monitor's frame: one whose window or monitor went away
    // may have no frames of its own left. Each one steps on its own monitor's.
    void onPreChecks(PHLMONITOR mon) {
        for (auto& mp : g_morphs) {
            auto& m = *mp;
            if (!m.transformer)
                continue;
            const auto W   = m.window.lock();
            const auto MON = m.monitor.lock();
            if (!W || !MON || !W->mapped() || W->m_monitor.lock() != MON || MON->m_transform != WL_OUTPUT_TRANSFORM_NORMAL) {
                finish(m, "gone");
                continue;
            }
            if (msSince(m.start) > MORPH_MAX_MS) {
                finish(m, "timeout");
                continue;
            }
            if (MON != mon)
                continue;

            step(m, W, mon);
            const bool MOVING = W->sizeAnimation()->isBeingAnimated() || held(W);
            if (MOVING)
                m.settledAt.reset();
            else if (!m.settledAt)
                m.settledAt = Clock::now();
            const bool DRAWN = same(m.cur.size, (W->size(Geo::GEOMETRIC_GOAL) * mon->m_scale).round());
            if (!m.shownOk)
                finish(m, "failed");
            else if (!MOVING && (DRAWN || msSince(*m.settledAt) > UNDRAWN_MS))
                finish(m, DRAWN ? "drawn" : "undrawn");
        }
        std::erase_if(g_morphs, [](const UP<SMorph>& m) { return !m->transformer; });
        unsubscribeWhenIdle();
    }

    // keep frames coming while a morph waits on a still box
    void onStage(const Event::SRenderStageEvent& e) {
        if (e.stage != RENDER_POST)
            return;
        for (auto& m : g_morphs)
            if (const auto W = m->window.lock(); W && m->monitor.lock() == e.monitor)
                g_pHyprRenderer->damageWindow(W);
    }

    void subscribe() {
        g_unsubscribe.reset();
        if (!g_preChecks)
            g_preChecks = Event::bus()->m_events.render.preChecks.listen([](PHLMONITOR m) { onPreChecks(m); });
        if (!g_stage)
            g_stage = Event::bus()->m_events.render.stage.listen([](const Event::SRenderStageEvent& e) { onStage(e); });
    }

    void begin(const PHLWINDOW& w, SFrame old, const Vector2D& from, const Vector2D& to) {
        auto m         = makeUnique<SMorph>();
        m->window      = w;
        m->monitor     = w->m_monitor;
        m->cur         = std::move(old);
        m->goal        = to;
        m->legFrom     = m->cur.size;
        m->start       = Clock::now();
        m->transformer = w->effects().transformers()->emplace<CMorphTransformer>(m.get());
        watch(*m, w);
        debugEvent("morph", w, std::format("{:.0f}x{:.0f}->{:.0f}x{:.0f}", from.x, from.y, to.x, to.y));
        g_morphs.push_back(std::move(m));
        subscribe();
        g_pHyprRenderer->damageWindow(w);
    }

    // a new goal while moving: carry on from what is on screen
    void retarget(SMorph& m, const PHLWINDOW& w, const Vector2D& to) {
        const auto FROM = w->sizeAnimation()->value();
        m.goal    = to;
        m.legFrom = m.cur.size;
        m.arrived = false;
        m.settledAt.reset();
        debugEvent("retarget", w, std::format("{:.0f}x{:.0f}->{:.0f}x{:.0f}", FROM.x, FROM.y, to.x, to.y));
    }

} // namespace mars_resize
