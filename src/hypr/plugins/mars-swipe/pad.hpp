// Reads the touchpad straight from evdev for finger-exact swipes: device discovery, slots, frames.
#pragma once
#include "common.hpp"

namespace mars_swipe {

bool padDriving();
void padWatch(bool on);
void closePad();
bool drainPad();
bool padBegin();

}
