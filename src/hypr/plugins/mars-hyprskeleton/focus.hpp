#pragma once
// Keyboard focus held on a card while its window is on the way.
#include "common.hpp"
#include "cards.hpp"

namespace mars_hyprskeleton {

struct SFocusHold {
    WP<SCard>           card;
    PHLWINDOWREF        previous;
    Time::steady_tp     since;
    std::optional<Time::steady_tp> takenAt;
    SP<CEventLoopTimer> retry;
};

inline SFocusHold              g_hold;
inline CHyprSignalListener     g_activeListener;
inline UP<SEventLoopDoLaterLock> g_holdTidy;

void stopHold();
void holdFocus(const SP<SCard>& card);
void letFocusGo(const SP<SCard>& card, bool restore);

}
