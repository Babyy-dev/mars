// mars-glass: the function hooks that swap a surface's blurred backdrop for the lens.
#pragma once

#include "look.hpp"

#include <vector>

namespace mars_glass {

    // the sides of a card that are not an edge, being on the screen's own edge
    struct SOpenSides {
        bool left = false, top = false, right = false, bottom = false;

        bool any() const {
            return left || top || right || bottom;
        }
    };

    // one card of a surface's blur region, as the backdrop draw will clip and round it
    struct SCardDraw {
        CBox    box; // monitor px, the same space as the surface's box
        CRegion clip; // the card's box with the render modifiers applied, as Hyprland clips to the region
        float   radius = 0.F; // monitor px
        float   power  = 2.F;
        SOpenSides open;
    };

    // The backdrop draw the next renderTextureInternal call should be, set while Hyprland draws a
    // blurred texture (its backdrop is `tex`) or a blurred rect (its backdrop is the first draw
    // with allowDim off). A surface with a blur region has its cards; without, it is drawn whole.
    struct SPending {
        bool                    armed = false;
        bool                    rect  = false;
        const Render::ITexture* tex   = nullptr;
        SLook                   look;
        std::vector<SCardDraw>  cards;
    };
    inline SPending g_pending;

    inline CFunctionHook*      g_textureHook     = nullptr; // CHyprOpenGLImpl::renderTextureInternal
    inline CFunctionHook*      g_blurTextureHook = nullptr; // CHyprOpenGLImpl::renderTextureWithBlurInternal
    inline CFunctionHook*      g_blurRectHook    = nullptr; // CHyprOpenGLImpl::renderRectWithBlurInternal
    inline CFunctionHook*      g_blurMainHook    = nullptr; // IHyprRenderer::blurMainFramebuffer
    inline CFunctionHook*      g_expandHook      = nullptr; // CHyprGLRenderer::expandBlurDamage
    inline CFunctionHook*      g_passHook        = nullptr; // CRenderPass::render
    inline CFunctionHook*      g_preBlurHook     = nullptr; // IHyprRenderer::preBlurForCurrentMonitor

    inline CHyprSignalListener g_optionsListener;

    // finds and test-hooks every function (throws when one can't be), then keeps them in only while an option is on
    void createHooks();
    // hooks in while any option of either set is on, out while none is; called between frames
    void syncHooks();
    bool hooksIn();
    void removeHooks();

} // namespace mars_glass
