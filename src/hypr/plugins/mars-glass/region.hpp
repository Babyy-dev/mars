// mars-glass: a surface's background-effect blur region split back into the rounded cards it was built from.
#pragma once

#include "common.hpp"

#include <vector>

namespace Desktop::View {
    class CWLSurface;
}

namespace mars_glass {

    struct SCard {
        CBox  box; // surface-local logical px
        float radius = 0.F;
        float power  = 2.F;
    };

    // The connected parts of `region`, each read as one rounded box: the shell sends a card as its
    // corner rows (1 px each, inset along a squircle) and one body rect. Cached by the region's rects.
    const std::vector<SCard>& cardsOf(const void* owner, const CRegion& region);
    void                      forgetCards();
    // the surface's glass is cards of its own (an ext-background-effect blur region), not its whole box
    bool hasOwnCards(const Desktop::View::CWLSurface& surface);

} // namespace mars_glass
