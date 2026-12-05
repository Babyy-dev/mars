// Reading a cursor theme's drawings of one shape at every size it has; kept apart from Hyprland's headers, which clash with Xlib's.
#pragma once

#include "frame.hpp"

#include <string>

namespace mars_shake {

    std::vector<ThemeSize> readThemeShape(const std::string& name, const std::string& theme);

}
