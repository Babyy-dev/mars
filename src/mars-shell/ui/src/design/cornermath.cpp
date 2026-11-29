#include "cornermath.h"

#include <algorithm>
#include <cmath>

namespace corners {

namespace {

double smoothstep(double from, double to, double x)
{
    const double t = std::clamp((x - from) / (to - from), 0.0, 1.0);
    return t * t * (3 - 2 * t);
}

}

double power(double radius, double halfShorterSide)
{
    const double fullness = radius / std::max(halfShorterSide, 1e-4);
    return std::lerp(CORNER_POWER, 2.0, smoothstep(CORNER_CIRCLE_FROM, 1.0, fullness));
}

double rowInset(double radius, double power, double rowFromCentre)
{
    const double rowReach = std::pow(std::abs(rowFromCentre), power);
    return radius - std::pow(std::max(0.0, std::pow(radius, power) - rowReach), 1 / power);
}

}
