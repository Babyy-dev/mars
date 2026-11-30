// mars-resize: a window whose box is moving to a new size, drawn as one frame by a transformer.
#pragma once

#include "frame.hpp"

namespace mars_resize {

    class CMorphTransformer;

    // A window whose box is moving to a new size.
    struct SMorph {
        PHLWINDOWREF       window;
        PHLMONITORREF      monitor;
        CMorphTransformer* transformer = nullptr; // owned by the window
        SFrame             cur;                   // the frame on screen
        SP<IFramebuffer>   banded;                // cur with a band moved, when one is
        SP<IFramebuffer>   shown;                 // what the transformer draws: cur.fb or banded
        Vector2D           shownSize;             // px of `shown` to draw
        bool               shownOk  = false;
        bool               moved[2] = {false, false};

        Vector2D                         goal;            // this leg's box size, logical
        Vector2D                         legFrom;         // the app's frame size when the leg began, px
        bool                             arrived = false; // the app has drawn this leg's new layout
        std::optional<Clock::time_point> sizedAt;         // when it first drew a size not yet shown
        Vector2D                         refused;         // the size of the latest frame that looked like the old layout
        std::optional<Clock::time_point> believedAt;      // when such a frame was taken as the new layout
        std::optional<Clock::time_point> settledAt;
        bool                             dirty = false; // the app committed since the last capture
        std::vector<std::pair<WP<CWLSurfaceResource>, CHyprSignalListener>> watched;

        Clock::time_point start;
        int               frames = 0;
        double            costMs = 0;
    };

    inline std::vector<UP<SMorph>> g_morphs;
    inline SFrame                  g_scratch; // the latest capture, until it is taken
    inline std::vector<PHLWINDOWREF> g_staleDrawers; // windows seen drawing their old content at a new size first

    inline CHyprSignalListener       g_preChecks, g_stage;
    inline UP<SEventLoopDoLaterLock> g_unsubscribe;

    SMorph* morphOf(const PHLWINDOW& w);
    void finish(SMorph& m, const char* why);
    void begin(const PHLWINDOW& w, SFrame old, const Vector2D& from, const Vector2D& to);
    void retarget(SMorph& m, const PHLWINDOW& w, const Vector2D& to);

} // namespace mars_resize
