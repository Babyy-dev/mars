// mars-resize: the group of windows held while their apps draw a new layout.
#pragma once

#include "common.hpp"

namespace mars_resize {

    inline std::vector<PHLWINDOWREF> g_tick;  // windows given a box this event-loop turn, free to wait
    inline UP<SEventLoopDoLaterLock> g_tickEnd, g_releaseLater, g_arrivalEnd;
    inline bool                      g_arrival = false; // a window opened or closed this turn
    inline CHyprSignalListener       g_opened, g_closed;

    bool held(const PHLWINDOW& w);
    bool animates(const PHLANIMVAR<Vector2D>& var);
    void release(const char* why);
    void markReady(const PHLWINDOW& w);
    void onNewBox(const PHLWINDOW& w, bool waits, bool free);
    void listenForArrivals();

} // namespace mars_resize
