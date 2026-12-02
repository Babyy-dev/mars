#include "springmath.h"

#include <algorithm>
#include <cmath>

namespace motion {

namespace {

constexpr double kMaxSubStepSeconds = 0.004;
constexpr double kSettledSpeedPerDistance = 10;

}

void stiffness(double response, double damping, double &k, double &c)
{
    const double angularFrequency = 2 * M_PI / response;
    k = angularFrequency * angularFrequency;
    c = 2 * damping * angularFrequency;
}

bool step(double &value, double &speed, double target, double k, double c, double dt,
          double settledDistance)
{
    const int subSteps = std::max(1, int(dt / kMaxSubStepSeconds));
    const double h = dt / subSteps;
    for (int i = 0; i < subSteps; ++i) {
        speed += (k * (target - value) - c * speed) * h;
        value += speed * h;
    }
    if (std::abs(target - value) < settledDistance
        && std::abs(speed) < settledDistance * kSettledSpeedPerDistance) {
        value = target;
        speed = 0;
        return false;
    }
    return true;
}

}
