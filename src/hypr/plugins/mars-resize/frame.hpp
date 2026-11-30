// mars-resize: one captured frame of an app, the pool of buffers it is drawn into, and weighing it.
#pragma once

#include "common.hpp"

namespace mars_resize {

    // One frame of the app, drawn at its own size into the top-left of a monitor-sized buffer
    // (the size Hyprland's offscreen projection expects).
    struct SFrame {
        SP<IFramebuffer>     fb;
        Vector2D             size;                          // px; 0 = none
        std::vector<uint8_t> luma;                          // downscaled luminance, lw x lh; empty = not weighed
        int                  lw = 0, lh = 0, div = 1;
        double               band[2][2]  = {{0, 0}, {0, 0}}; // widest flat band per axis, frame px
        bool                 bandsKnown = false;

        bool hasBand() const {
            return band[0][1] > band[0][0] || band[1][1] > band[1][0];
        }
    };

    // monitor-sized buffers of finished frames, reused while windows keep resizing
    inline std::vector<SP<IFramebuffer>> g_pool;

    inline SP<IFramebuffer>     g_small; // downscaled copy for weighing
    inline std::vector<uint8_t> g_pixels;

    void recycle(SP<IFramebuffer>& fb, bool keep);
    bool readyTarget(SP<IFramebuffer>& fb, const PHLMONITOR& mon, const char* name);
    bool capture(const PHLWINDOW& w, const PHLMONITOR& mon, SFrame& out);
    void weigh(SFrame& f);
    double overlapDiff(const SFrame& a, const SFrame& b);

} // namespace mars_resize
