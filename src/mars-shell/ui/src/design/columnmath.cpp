#include "columnmath.h"

#include <algorithm>
#include <cmath>

namespace columns {

double clamped(double wanted, const Limits &limits)
{
    return std::clamp(std::round(wanted), limits.least, std::max(limits.least, limits.most));
}

double fit(double longestName, const Limits &limits)
{
    return clamped(std::ceil(longestName) + limits.rowRoom, limits);
}

}
