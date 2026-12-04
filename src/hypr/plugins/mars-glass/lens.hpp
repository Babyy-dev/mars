// mars-glass: the lens shader and the draw of one surface's backdrop through it.
#pragma once

#include "hooks.hpp"

#include <span>

namespace mars_glass {

    // one rounded box the backdrop is drawn into
    struct SLensShape {
        CBox           box;      // monitor px, before the render modifiers, as Hyprland's box
        Vector2D       uv0, uv1; // the box's place in the backdrop
        float          radius = 0.F;
        float          power  = 2.F;
        const CRegion* clip   = nullptr; // drawn only inside it as well, when set
        SOpenSides     open;
    };

    // the surface's whole box, rounded as Hyprland rounds it
    SLensShape wholeShape(const CBox& box, const STextureData& data);
    // one card of it, read from the matching part of the backdrop
    SLensShape cardShape(const SLensShape& whole, const SCardDraw& card);

    // the edge band's widest, in logical px, and where in it (0 inner end, 1 rim) the unblurred copy starts to show
    constexpr float BAND_PX    = 44.F;
    constexpr float SHARP_FROM = 0.3F;

    // both programs (with and without the mirror output), or neither; needs the EGL context current
    bool compileShader();
    bool shaderReady();
    void destroyShader();
    // draws `tex` (a blurred backdrop) into each shape as Hyprland's renderTextureInternal would, through the lens;
    // `sharp`: the same backdrop unblurred, px for px, which the edge bends instead (null: the edge bends `tex`);
    // `mirror`: the framebuffer's mirror texture is written too, as Hyprland's USE_MIRROR shaders write it
    void drawLens(Render::GL::CHyprOpenGLImpl* gl, Render::CRenderContext& ctx, const SP<Render::ITexture>& tex, const SP<Render::ITexture>& sharp,
                  std::span<const SLensShape> shapes, const STextureData& data, const SLook& l, bool mirror);

} // namespace mars_glass
