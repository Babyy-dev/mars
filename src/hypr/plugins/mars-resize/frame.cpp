// mars-resize: the buffer pool, capturing an app's frame, and weighing it (luminance, flat bands).
#include "frame.hpp"

namespace mars_resize {

    SP<IFramebuffer> pooledFB(const char* name) {
        if (g_pool.empty())
            return g_pHyprRenderer->createFB(name);
        auto fb = std::move(g_pool.back());
        g_pool.pop_back();
        return fb;
    }

    // `keep`: windows are still resizing, so the buffer is kept for the next capture (the pool
    // empties when they settle); otherwise it is freed
    void recycle(SP<IFramebuffer>& fb, bool keep) {
        if (fb && keep && g_pool.size() < POOL_MAX)
            g_pool.push_back(std::move(fb));
        fb.reset();
    }

    // a monitor-sized target to draw into outside any render pass
    bool readyTarget(SP<IFramebuffer>& fb, const PHLMONITOR& mon, const char* name) {
        if (!fb)
            fb = pooledFB(name);
        if (fb->m_size != mon->m_pixelSize && !fb->alloc(mon->m_pixelSize.x, mon->m_pixelSize.y, DRM_FORMAT_ABGR8888))
            return false;
        fb->setImageDescription(mon->workBufferImageDescription());
        return true;
    }

    // The app's committed surfaces at their own size, without decorations or rounding.
    // Outside any render pass only: inside one it gives up before touching GL state.
    bool capture(const PHLWINDOW& w, const PHLMONITOR& mon, SFrame& out) {
        if (g_pHyprRenderer->context().active())
            return false;
        const auto SURFACE = surfaceOf(w);
        if (!SURFACE || !SURFACE->m_current.texture || !mon->m_output)
            return false;

        CBox geometry = w->backend().geometry().box; // without the app's own shadows
        if (geometry.empty())
            geometry = CBox{{}, SURFACE->m_current.size};
        const Vector2D SIZE = (geometry.size() * mon->m_scale).round();
        if (SIZE.x < MIN_FRAME_PX || SIZE.y < MIN_FRAME_PX || SIZE.x > mon->m_pixelSize.x || SIZE.y > mon->m_pixelSize.y)
            return false;
        if (!readyTarget(out.fb, mon, "mars-resize frame"))
            return false;

        CRegion damage{0, 0, SIZE.x + 2, SIZE.y + 2};
        if (!g_pHyprRenderer->beginFullFakeRender(mon, damage, out.fb))
            return false;
        auto& ctx = g_pHyprRenderer->context();
        g_pHyprRenderer->draw(ctx, CClearPassElement::SClearData{CHyprColor(0, 0, 0, 0)});
        bool ok = true;
        SURFACE->breadthfirst(
            [&](SP<CWLSurfaceResource> s, const Vector2D& offset, void*) {
                const auto& st = s->m_current;
                if (!st.texture || st.size.x < 1 || st.size.y < 1)
                    return;
                if (!st.texture->ok()) {
                    ok = false;
                    return;
                }
                // the viewport's source crop, without Hyprland's fit-to-window UV
                auto& rd = ctx.m_data;
                if (st.viewport.hasSource && st.bufferSize.x > 0 && st.bufferSize.y > 0) {
                    rd.primarySurfaceUVTopLeft     = st.viewport.source.pos() / st.bufferSize;
                    rd.primarySurfaceUVBottomRight = (st.viewport.source.pos() + st.viewport.source.size()) / st.bufferSize;
                } else
                    rd.primarySurfaceUVTopLeft = rd.primarySurfaceUVBottomRight = Vector2D{-1, -1};
                CTexPassElement::SRenderData data;
                data.tex           = st.texture;
                data.box           = CBox{offset - geometry.pos(), st.size}.scale(mon->m_scale).round();
                data.allowCustomUV = true;
                data.surface       = s;
                g_pHyprRenderer->draw(ctx, data, CRegion{data.box});
            },
            nullptr);
        ctx.m_data.primarySurfaceUVTopLeft = ctx.m_data.primarySurfaceUVBottomRight = Vector2D{-1, -1};
        g_pHyprRenderer->endRender();

        out.size = ok ? SIZE : Vector2D{};
        out.luma.clear();
        out.band[0][0] = out.band[0][1] = out.band[1][0] = out.band[1][1] = 0;
        out.bandsKnown                                                    = false;
        return ok;
    }

    // The widest run of bins whose neighbours never differ along the axis, in any row: a band
    // that can be narrowed or widened without changing how anything in it looks. Frame px,
    // one bin in from each end; away from the outer 2% (borders, scrollbars).
    std::array<double, 2> flatBand(const std::vector<uint8_t>& px, int W, int H, int div, int ax) {
        const int  N = ax ? H : W, ACROSS = ax ? W : H, MARGIN = std::max(1, N / 50);
        const auto AT = [&](int along, int across) { return &px[((size_t)(ax ? along : across) * W + (ax ? across : along)) * 4]; };
        int        bestFrom = 0, bestLen = 0, from = -1;
        for (int i = MARGIN; i < N - 1 - MARGIN; i++) {
            bool flat = true;
            for (int c = 0; c < ACROSS && flat; c++) {
                const uint8_t *A = AT(i, c), *B = AT(i + 1, c);
                for (int k = 0; k < 4; k++)
                    flat = flat && std::abs(A[k] - B[k]) <= FLAT;
            }
            if (flat && from < 0)
                from = i;
            if ((!flat || i == N - 2 - MARGIN) && from >= 0) {
                const int LAST = flat ? i : i - 1; // steps from..LAST are flat: bins from..LAST+1 match
                if (LAST - from > bestLen) {
                    bestLen  = LAST - from;
                    bestFrom = from;
                }
                from = -1;
            }
        }
        if (bestLen <= 0)
            return {0, 0};
        return {(double)(bestFrom + 1) * div, (double)(bestFrom + 1 + bestLen) * div};
    }

    // A downscaled copy of the frame: its luminance, for comparing layouts, and its flat bands.
    // Outside any render pass only.
    void weigh(SFrame& f) {
        f.luma.clear();
        f.band[0][0] = f.band[0][1] = f.band[1][0] = f.band[1][1] = 0;
        f.bandsKnown                                              = true; // none, if it can't be weighed
        auto* SRC = f.fb ? dynamic_cast<Render::GL::CGLFramebuffer*>(f.fb.get()) : nullptr;
        if (!SRC || f.size.x < MIN_FRAME_PX || f.size.y < MIN_FRAME_PX || g_pHyprRenderer->context().active())
            return;
        const int DIV = std::max(1, (int)std::ceil(std::max(f.size.x / WEIGH_W, f.size.y / WEIGH_H)));
        // whole bins only, so the same content always lands on the same samples
        const int W = (int)(f.size.x / DIV), H = (int)(f.size.y / DIV);
        if (!g_small)
            g_small = g_pHyprRenderer->createFB("mars-resize weigh");
        if ((g_small->m_size.x < W || g_small->m_size.y < H) && !g_small->alloc(std::max<int>(W, g_small->m_size.x), std::max<int>(H, g_small->m_size.y), DRM_FORMAT_ABGR8888))
            return;
        auto* dst = dynamic_cast<Render::GL::CGLFramebuffer*>(g_small.get());
        if (!dst)
            return;

        GLint readWas = 0, drawWas = 0;
        glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &readWas);
        glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &drawWas);
        const bool SCISSOR = glIsEnabled(GL_SCISSOR_TEST);
        glDisable(GL_SCISSOR_TEST);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, SRC->getFBID());
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, dst->getFBID());
        glBlitFramebuffer(0, 0, W * DIV, H * DIV, 0, 0, W, H, GL_COLOR_BUFFER_BIT, GL_LINEAR);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, dst->getFBID());
        g_pixels.resize((size_t)W * H * 4);
        glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, g_pixels.data());
        glBindFramebuffer(GL_READ_FRAMEBUFFER, readWas);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, drawWas);
        if (SCISSOR)
            glEnable(GL_SCISSOR_TEST);

        // luminance with alpha folded in (a transparent pixel reads darker), scaled to 0-255
        f.luma.resize((size_t)W * H);
        for (size_t i = 0; i < f.luma.size(); i++) {
            const uint8_t* p = &g_pixels[i * 4];
            f.luma[i]        = (uint8_t)std::clamp((0.3F * p[0] + 0.59F * p[1] + 0.11F * p[2] + 0.5F * p[3]) / 1.5F, 0.F, 255.F);
        }
        f.lw  = W;
        f.lh  = H;
        f.div = DIV;
        for (int ax = 0; ax < 2; ax++) {
            const auto B  = flatBand(g_pixels, W, H, DIV, ax);
            f.band[ax][0] = B[0];
            f.band[ax][1] = B[1];
        }
    }

    // mean luminance difference (0-255) of two weighed frames where they overlap, from the top left
    double overlapDiff(const SFrame& a, const SFrame& b) {
        if (a.luma.empty() || b.luma.empty())
            return 255;
        const auto PX = [](const SFrame& f, double x, double y) {
            return (int)f.luma[(size_t)std::clamp((int)(y / f.div), 0, f.lh - 1) * f.lw + std::clamp((int)(x / f.div), 0, f.lw - 1)];
        };
        const double W = std::min(a.size.x, b.size.x), H = std::min(a.size.y, b.size.y);
        double       d = 0;
        int          n = 0;
        for (double y = 4; y < H; y += 8)
            for (double x = 4; x < W; x += 8, n++)
                d += std::abs(PX(a, x, y) - PX(b, x, y));
        return n ? d / n : 255;
    }

} // namespace mars_resize
