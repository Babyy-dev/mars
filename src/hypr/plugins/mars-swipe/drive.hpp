// Follows the fingers: turns finger travel into workspace preview offsets and measures the release velocity.
#pragma once
#include "common.hpp"

namespace mars_swipe {

double releaseVelocity(uint32_t endTime);
void drive(double step, uint32_t timeUs);

}
