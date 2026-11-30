// The spring that settles a swipe: its shape, the velocity cap, applying it to a workspace offset and handing configs back.
#pragma once
#include "common.hpp"

namespace mars_swipe {

STracked* tracked(const PHLWORKSPACE& ws);
bool springRunning(const PHLWORKSPACE& ws);
double capVelocity(double distancePx, double velocityPx, double limitPx);
void applySpring(const PHLWORKSPACE& ws, const Vector2D& from, double velocityPx, bool vertical, bool rubberBand);
void releaseTracked();

}
