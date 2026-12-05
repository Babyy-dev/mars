// A hyprcursor theme's frames made into pixels: SVG drawn at any side, PNG decoded; kept apart from Hyprland's headers, which clash with glib's.
#pragma once
#include "frame.hpp"

#include <optional>

namespace mars_shake {

    std::optional<SThemeFrame> drawnSvg(const std::vector<unsigned char>& svg, int side, double hotShareX, double hotShareY);
    std::optional<SThemeFrame> decodedPng(const std::vector<unsigned char>& png, double hotShareX, double hotShareY);

}
