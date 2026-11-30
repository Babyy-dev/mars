#pragma once
// Drawing of the cards: icon raster, letter tile, caption, glass and border passes.
#include "common.hpp"

namespace mars_hyprskeleton {

SP<Hyprgraphics::CCairoSurface> rasterIcon(const std::string& path, double scale);
std::string firstLetter(const std::string& name);
void drawCards(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode, bool floating);
void drawHandoffBorders(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode);

}
