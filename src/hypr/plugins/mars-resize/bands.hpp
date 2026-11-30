// mars-resize: drawing a frame into its box, with its flat bands moved.
#pragma once

#include "frame.hpp"

namespace mars_resize {

    inline SP<CShader> g_shader;

    Map axisMap(double own, double box, const double band[2], bool* moved);
    bool ensureShader();
    bool drawBands(const SFrame& frame, SP<IFramebuffer>& out, const PHLMONITOR& mon, const Vector2D& boxPx, const std::array<Map, 2>& maps);

} // namespace mars_resize
