// mars-resize: the config handle, constants, type aliases and small helpers every file shares.
#pragma once

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/plugins/HookSystem.hpp>
#include <hyprland/src/ipc/s2/S2.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/desktop/view/window/WindowMetadata.hpp>
#include <hyprland/src/desktop/view/window/WindowEffectsController.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/protocols/core/Compositor.hpp>
#include <hyprland/src/managers/eventLoop/EventLoopManager.hpp>
#include <hyprland/src/managers/eventLoop/EventLoopTimer.hpp>
#include <hyprland/src/layout/LayoutManager.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/OpenGL.hpp>
#include <hyprland/src/render/Shader.hpp>
#include <hyprland/src/render/Framebuffer.hpp>
#include <hyprland/src/render/gl/GLFramebuffer.hpp>
#include <hyprland/src/render/Texture.hpp>
#include <hyprland/src/render/Context.hpp>
#include <hyprland/src/render/pass/ClearPassElement.hpp>
#include <hyprland/src/render/pass/TexPassElement.hpp>
#include <hyprland/src/render/transformer/TransformerList.hpp>
#include <hyprland/src/config/values/types/BoolValue.hpp>
#include <hyprland/src/config/values/types/FloatValue.hpp>
#include <hyprland/src/output/Monitor.hpp>

#include <array>
#include <chrono>
#include <cmath>
#include <optional>
#include <vector>

using namespace Render;
using Render::GL::g_pHyprOpenGL;

namespace mars_resize {

    using Clock      = std::chrono::steady_clock;
    using Geo        = Desktop::View::IGeometric;
    using RenderCtx  = Render::CRenderContext;
    using AnimConfig = Hyprutils::Animation::SAnimationPropertyConfig;
    using Map        = std::array<float, 4>;

    inline HANDLE PHANDLE = nullptr;

    inline struct SConfig {
        SP<Config::Values::CBoolValue>  enabled;
        SP<Config::Values::CBoolValue>  bands;
        SP<Config::Values::CFloatValue> wait;
        SP<Config::Values::CBoolValue>  debug;
    } cfg;


    // A frame at a new size that still shows the old content is refused for this long, then
    // shown anyway. Separate from `wait`, the group's hold: a group let go at `wait` moves
    // with the old frame scaled until the new layout comes.
    constexpr double FOLLOW_MS    = 50;  // a frame at a new size that still looks like the old layout is the new layout after this...
    constexpr double READY_MS     = 250; // ...or after this, for a window seen drawing its old content at a new size first
    constexpr double NEW_LAYOUT   = 0.5;  // mean luminance step (0-255) that tells a new layout from the old content
    constexpr double UNDRAWN_MS   = 300;  // a settled box whose app never draws its size is left to Hyprland
    constexpr double MORPH_MAX_MS = 4000; // no morph lasts longer
    constexpr double SAME_PX      = 2;    // frame sizes this close count as the same
    constexpr int    FLAT         = 2;    // largest step (0-255, any channel) inside a flat band
    constexpr double STRETCH      = 2;    // a flat band widens to at most this many times its own width
    constexpr double WEIGH_W = 640, WEIGH_H = 400; // the downscaled copy fits in this
    constexpr double MIN_FRAME_PX = 16; // smaller frames are left to Hyprland
    constexpr double MIN_BAND_PX  = 4;  // narrower flat bands are not used
    constexpr size_t POOL_MAX     = 4;  // buffers kept for reuse while windows resize

    inline double msSince(Clock::time_point t) {
        return std::chrono::duration<double, std::milli>(Clock::now() - t).count();
    }

    inline bool same(const Vector2D& a, const Vector2D& b) {
        return std::abs(a.x - b.x) <= SAME_PX && std::abs(a.y - b.y) <= SAME_PX;
    }

    // debug: one socket2 line per step, `marsresize>>STEP,APP,DETAIL`
    inline void debugEvent(const std::string& step, const PHLWINDOW& w, const std::string& detail) {
        if (!cfg.debug->value())
            return;
        if (const auto& s = IPC::Socket2::sock())
            s->postEvent({.event = "marsresize", .data = std::format("{},{},{}", step, w->metadata().appID(), detail)});
    }

    inline SP<CWLSurfaceResource> surfaceOf(const PHLWINDOW& w) {
        const auto S = w->wlSurface();
        return S ? S->resource() : nullptr;
    }
} // namespace mars_resize
