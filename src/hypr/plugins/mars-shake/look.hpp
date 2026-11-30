// The enlarged cursor's picture: the theme's own larger drawings of the current shape, or the shown image scaled when there are none.
#pragma once
#include "common.hpp"

namespace mars_shake {

    struct SPicture {
        SP<Render::ITexture> texture;
        Vector2D             pixels;
        Vector2D             hotspot;
    };

    struct SPlaced {
        SP<Render::ITexture> texture;
        CBox                 box;
    };

    void              prepareLook();
    void              releaseLook();
    std::optional<SPlaced> placeCursor(const PHLMONITOR& mon, double scale);
    CBox              cursorBoxGlobal(double scale);

}
