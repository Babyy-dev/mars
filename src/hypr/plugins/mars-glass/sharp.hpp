// mars-glass: an unblurred copy of what each blur read, for the lens's edge to bend.
#pragma once

#include "common.hpp"

namespace mars_glass {

    // copies `region` (the blur's px) of the framebuffer Hyprland's blur just read into the monitor's copy that goes with `blurred`, the blur's output;
    // `bends`: the draw that asked for this blur bends its edge (a live blur is copied only then, the monitor's pre-blur once sharpFor asked for it)
    void keepSharp(Render::CRenderContext& ctx, const CRegion& region, const SP<Render::IFramebuffer>& blurred, bool bends);
    // of a live blur's `grown` area, what the lens can read unblurred: the shape's edge band, from where the copy shows out to `reach`;
    // all of it when the shape is unknown or the surface's glass is cards of its own
    CRegion sharpArea(Render::CRenderContext& ctx, const CRegion& grown, const Render::SBlurContext& context, double reach);
    // brackets Hyprland's pre-blur: the copy taken inside goes with the monitor's blur framebuffer
    void beginPreBlur(Render::CRenderContext& ctx);
    void endPreBlur(Render::CRenderContext& ctx);
    // the unblurred copy that matches `blurred` px for px, or null: the lens then bends the blurred backdrop alone.
    // The first ask for the monitor's pre-blur finding no copy has that pre-blur redone with one.
    SP<Render::ITexture> sharpFor(Render::CRenderContext& ctx, const SP<Render::ITexture>& blurred);
    // the monitor's pass is drawn: its live copy goes back to Hyprland's work buffers
    void releaseLive(Render::CRenderContext& ctx);
    // frees one monitor's copies, or every copy, with the EGL context made current
    void dropSharp(MONITORID monitor);
    void dropSharp();

} // namespace mars_glass
