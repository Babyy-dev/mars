// One frame of a theme's picture of a shape, as premultiplied ARGB pixels with its hotspot; shared by the parts that read themes, which keep apart from Hyprland's headers.
#pragma once

#include <cstdint>
#include <vector>

namespace mars_shake {

    struct SThemeFrame {
        int                   width  = 0;
        int                   height = 0;
        int                   hotX   = 0;
        int                   hotY   = 0;
        std::vector<uint32_t> pixels;
    };

    using ThemeSize = std::vector<SThemeFrame>;

}
