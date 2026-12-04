// mars-glass: an unblurred copy of what each blur read, for the lens's edge to bend.
#include "sharp.hpp"

#include "lens.hpp"
#include "region.hpp"

#include <hyprland/src/config/ConfigValue.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/helpers/cm/ColorManagement.hpp>
#include <hyprland/src/output/MonitorResources.hpp>
#include <hyprland/src/render/SceneResources.hpp>
#include <hyprland/src/render/blur/Provider.hpp>
#include <hyprland/src/render/gl/GLFramebuffer.hpp>

#include <cmath>
#include <optional>
#include <unordered_map>

namespace mars_glass {

    namespace {

        // fb: one of the monitor's work buffers, held while the copy is
        struct SCopy {
            SP<Render::IFramebuffer> fb;
            WP<Render::ITexture>     with; // the blurred texture it was taken for
        };

        // live: the last live blur's, drawn right after it and given back when the pass ends;
        // pre: the monitor's pre-blur, kept until Hyprland redoes it, once a draw has asked for it
        struct SMonitorCopies {
            SCopy live, pre;
            bool  preWanted = false;
            bool  preUsed   = false;
        };

        std::unordered_map<MONITORID, SMonitorCopies> g_copies;

        enum class ePreBlur : uint8_t {
            NONE,
            KEPT,   // into the monitor's blur framebuffer, copied
            UNKEPT, // not asked for yet, or into an isolated scene's
        };
        ePreBlur g_preBlur       = ePreBlur::NONE;
        bool     g_preBlurCopied = false;

        // mirrors IHyprRenderer::blurMainFramebuffer's choice of what to blur
        SP<Render::IFramebuffer> mainBlurSource(Render::CRenderContext& ctx) {
            if (!ctx.m_backdropCaptures.empty() && ctx.m_backdropCaptures.back().framebuffer)
                return ctx.m_backdropCaptures.back().framebuffer;
            return ctx.m_data.currentFB;
        }

        // The lens repeats the dual Kawase prepare and finish on the copy, clamping as an 8- or 10-bit buffer does. Other variants finish otherwise, and a work buffer
        // that needs CM is converted to sRGB and back around the tone steps (Kawase's skipCM), which the lens doesn't repeat.
        bool toneMatches(Render::CRenderContext& ctx, DRMFormat format) {
            if (format == DRM_FORMAT_ABGR16161616F || format == DRM_FORMAT_XBGR16161616F)
                return false;
            static auto PVARIANT = CConfigValue<Config::INTEGER>("decoration:blur:variant");
            if (*PVARIANT != sc<Config::INTEGER>(Render::eBlurType::BLUR_DUAL_KAWASE))
                return false;
            const auto WORK = g_pHyprRenderer->workBufferImageDescription(ctx);
            return WORK && !WORK->needsCM(NColorManagement::getDefaultImageDescription());
        }

        // a work buffer of the source's size and format, without the mirror attachment a blit would also write
        SP<Render::IFramebuffer> workBufferLike(Render::CRenderContext& ctx, const PHLMONITOR& mon, const SP<Render::IFramebuffer>& like) {
            auto*      resources = mon->resources().get();
            const auto DESC      = g_pHyprRenderer->workBufferImageDescription(ctx);
            if (!resources || !DESC)
                return nullptr;
            const auto SIZE = like->m_size == mon->m_transformedSize ? std::nullopt : std::optional<Vector2D>{like->m_size};
            auto       fb   = resources->getUnusedWorkBuffer(like->m_drmFormat, DESC, SIZE);
            if (!fb || !fb->isAllocated() || fb->m_size != like->m_size || fb->m_drmFormat != like->m_drmFormat)
                return nullptr;
            return fb;
        }

        // Kawase scissors its passes to the damage rects as they are, so a rect is the same px in the source, the blur and the copy.
        // Hyprland's draws leave the scissor off when done; the next one turns it on for its own rects.
        bool copyRegion(const SP<Render::IFramebuffer>& from, const SP<Render::IFramebuffer>& to, const CRegion& region) {
            auto* src = dynamic_cast<Render::GL::CGLFramebuffer*>(from.get());
            auto* dst = dynamic_cast<Render::GL::CGLFramebuffer*>(to.get());
            if (!src || !dst || !src->getFBID() || !dst->getFBID())
                return false;
            auto*                                gl = Render::GL::g_pHyprOpenGL.get();
            Render::GL::CFramebufferBindingGuard bindings{Render::GL::g_pHyprOpenGL};
            gl->disableScissor();
            gl->bindFramebuffer(GL_READ_FRAMEBUFFER, src->getFBID());
            gl->bindFramebuffer(GL_DRAW_FRAMEBUFFER, dst->getFBID());
            region.forEachRect([](const auto& r) { glBlitFramebuffer(r.x1, r.y1, r.x2, r.y2, r.x1, r.y1, r.x2, r.y2, GL_COLOR_BUFFER_BIT, GL_NEAREST); });
            return true;
        }

        bool isMonitorBlur(const PHLMONITOR& mon, const SP<Render::ITexture>& tex) {
            const auto* RESOURCES = mon->resources().get();
            return RESOURCES && RESOURCES->m_blurFB && RESOURCES->m_blurFB->getTexture() == tex;
        }

    } // namespace

    void keepSharp(Render::CRenderContext& ctx, const CRegion& region, const SP<Render::IFramebuffer>& blurred, bool bends) {
        const auto MON = ctx.m_data.pMonitor.lock();
        const bool PRE = g_preBlur == ePreBlur::KEPT;
        if (!MON || g_preBlur == ePreBlur::UNKEPT)
            return;
        auto& copy = PRE ? g_copies[MON->m_id].pre : g_copies[MON->m_id].live;
        copy       = {};
        if (!PRE && !bends)
            return;

        const auto SRC     = mainBlurSource(ctx);
        const auto BLURRED = blurred ? blurred->getTexture() : nullptr;
        if (!SRC || !SRC->isAllocated() || !SRC->getTexture() || !BLURRED || SRC->m_size != BLURRED->m_size || !toneMatches(ctx, SRC->m_drmFormat))
            return;
        const CRegion AREA = region.copy().intersect(0, 0, SRC->m_size.x, SRC->m_size.y);
        if (AREA.empty())
            return;
        auto fb = workBufferLike(ctx, MON, SRC);
        if (!fb || !copyRegion(SRC, fb, AREA))
            return;
        copy.fb = std::move(fb);
        if (PRE)
            g_preBlurCopied = true;
        else
            copy.with = BLURRED;
    }

    CRegion sharpArea(Render::CRenderContext& ctx, const CRegion& grown, const Render::SBlurContext& context, double reach) {
        const auto MON     = ctx.m_data.pMonitor.lock();
        const auto SURFACE = Desktop::View::CWLSurface::fromResource(ctx.m_data.surface.lock());
        if (!MON || !context.shape || (SURFACE && hasOwnCards(*SURFACE)))
            return grown;
        const auto& SHAPE = *context.shape;
        const auto  INSET = std::ceil((1.F - SHARP_FROM) * BAND_PX * MON->m_scale + SHAPE.radius) + 1;
        CBox        outer = SHAPE.box.copy().expand(reach).round();
        CBox        inner = SHAPE.box.copy().expand(-INSET).round();
        CRegion     ring{outer};
        if (inner.w > 0 && inner.h > 0)
            ring.subtract(inner);
        return ring.intersect(grown);
    }

    void beginPreBlur(Render::CRenderContext& ctx) {
        g_preBlur       = ePreBlur::UNKEPT;
        g_preBlurCopied = false;
        const auto MON  = ctx.m_data.pMonitor.lock();
        if (!MON)
            return;
        const auto* RESOURCES = MON->resources().get();
        const auto  SCENE     = ctx.sceneResources();
        const auto  DEST      = SCENE ? SCENE->blurFramebuffer() : (RESOURCES ? RESOURCES->m_blurFB : nullptr);
        if (!RESOURCES || !DEST || DEST != RESOURCES->m_blurFB)
            return;
        const auto IT = g_copies.find(MON->m_id);
        if (IT == g_copies.end() || !IT->second.preWanted)
            return;
        if (!IT->second.preUsed) {
            IT->second.preWanted = false;
            IT->second.pre       = {};
            return;
        }
        IT->second.preUsed = false;
        IT->second.pre.with.reset();
        g_preBlur = ePreBlur::KEPT;
    }

    void endPreBlur(Render::CRenderContext& ctx) {
        const auto MON = ctx.m_data.pMonitor.lock();
        if (MON && g_preBlur == ePreBlur::KEPT && g_preBlurCopied) {
            const auto* RESOURCES = MON->resources().get();
            auto&       pre       = g_copies[MON->m_id].pre;
            const auto  DEST      = RESOURCES ? RESOURCES->m_blurFB : nullptr;
            if (DEST && DEST->isAllocated() && pre.fb && DEST->m_size == pre.fb->m_size)
                pre.with = DEST->getTexture();
        }
        g_preBlur       = ePreBlur::NONE;
        g_preBlurCopied = false;
    }

    SP<Render::ITexture> sharpFor(Render::CRenderContext& ctx, const SP<Render::ITexture>& blurred) {
        const auto MON = ctx.m_data.pMonitor.lock();
        if (!MON || !blurred)
            return nullptr;
        auto& copies = g_copies[MON->m_id];
        if (copies.live.fb && copies.live.with.lock() == blurred)
            return copies.live.fb->getTexture();
        if (copies.pre.fb && copies.pre.with.lock() == blurred) {
            copies.preUsed = true;
            return copies.pre.fb->getTexture();
        }
        if (!copies.preWanted && isMonitorBlur(MON, blurred)) {
            copies.preWanted   = true;
            copies.preUsed     = true;
            MON->m_blurFBDirty = true;
            g_pHyprRenderer->damageMonitor(MON);
        }
        return nullptr;
    }

    void releaseLive(Render::CRenderContext& ctx) {
        const auto MON = ctx.m_data.pMonitor.lock();
        if (!MON)
            return;
        const auto IT = g_copies.find(MON->m_id);
        if (IT != g_copies.end())
            IT->second.live = {};
    }

    void dropSharp(MONITORID monitor) {
        const auto IT = g_copies.find(monitor);
        if (IT == g_copies.end())
            return;
        Render::GL::g_pHyprOpenGL->makeEGLCurrent();
        g_copies.erase(IT);
    }

    void dropSharp() {
        g_preBlur       = ePreBlur::NONE;
        g_preBlurCopied = false;
        if (g_copies.empty())
            return;
        Render::GL::g_pHyprOpenGL->makeEGLCurrent();
        g_copies.clear();
    }

} // namespace mars_glass
