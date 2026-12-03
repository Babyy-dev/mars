// Tells the shell where the swiped page is drawn and when the swipe is over, as marsswipe>> lines on Hyprland's event socket.
#pragma once
#include "common.hpp"

namespace mars_swipe {

void reportSwipe();
void reportOver();

}
