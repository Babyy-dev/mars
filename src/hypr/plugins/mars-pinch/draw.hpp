// mars-pinch: the shrinking desktop drawn over the frame, the snapshot it is drawn from, and the screen captures that keep seeing the desktop.
#pragma once
#include "common.hpp"

namespace mars_pinch {

    inline CFunctionHook* g_mirrorHook = nullptr;

    void startDrawing(const PHLMONITOR& mon);
    void stopDrawing();
    void redraw();
    void exitDraw();
    bool onSaveBufferForMirror(Render::GL::CHyprOpenGLImpl* self, Render::CRenderContext& ctx, const CBox& box);

}
