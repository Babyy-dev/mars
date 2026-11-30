// Reading a cursor theme's drawings of one shape at every size it has; kept apart from Hyprland's headers, which clash with Xlib's.
#pragma once

#include <cstdint>
#include <string>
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

    std::vector<ThemeSize> readThemeShape(const std::string& name, const std::string& theme);

}
