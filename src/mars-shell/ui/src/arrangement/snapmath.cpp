#include "snapmath.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <optional>

namespace arrangement {

namespace {

constexpr double kMagnetReach = 80;
constexpr double kLeastSharedShare = 0.2;
constexpr double kOverlapSlack = 0.5;

double along(double held, double length, double otherStart, double otherLength)
{
    const double kept = std::min(length, otherLength) * kLeastSharedShare;
    const double clamped =
        std::max(otherStart - length + kept, std::min(otherStart + otherLength - kept, held));
    const std::array<double, 3> magnets = {otherStart, otherStart + otherLength - length,
                                           otherStart + (otherLength - length) / 2};
    for (const double magnet : magnets)
        if (std::abs(clamped - magnet) < kMagnetReach)
            return magnet;
    return clamped;
}

bool overlaps(const Box &a, const Box &b)
{
    return a.x < b.x + b.width - kOverlapSlack && b.x < a.x + a.width - kOverlapSlack
           && a.y < b.y + b.height - kOverlapSlack && b.y < a.y + a.height - kOverlapSlack;
}

bool vacant(const Box &place, const std::vector<Box> &others, const std::vector<Box> &avoiding)
{
    const auto overlapsPlace = [&place](const Box &other) { return overlaps(place, other); };
    return std::none_of(others.begin(), others.end(), overlapsPlace)
           && std::none_of(avoiding.begin(), avoiding.end(), overlapsPlace);
}

Spot beside(const std::vector<Box> &others)
{
    const Box *rightmost = &others.front();
    for (const Box &other : others)
        if (!(rightmost->x + rightmost->width > other.x + other.width))
            rightmost = &other;
    return {rightmost->x + rightmost->width, rightmost->y};
}

Spot nearestFree(double width, double height, Spot held, const std::vector<Box> &others,
                 const std::vector<Box> &avoiding)
{
    std::optional<Spot> best;
    double bestDistance = 0;
    for (const Box &other : others) {
        const double y = along(held.y, height, other.y, other.height);
        const double x = along(held.x, width, other.x, other.width);
        const std::array<Spot, 4> sides = {Spot{other.x + other.width, y}, Spot{other.x - width, y},
                                           Spot{x, other.y + other.height},
                                           Spot{x, other.y - height}};
        for (const Spot &side : sides) {
            if (!vacant({side.x, side.y, width, height}, others, avoiding))
                continue;
            const double distance = std::hypot(side.x - held.x, side.y - held.y);
            if (!best || distance < bestDistance) {
                best = side;
                bestDistance = distance;
            }
        }
    }
    return best ? *best : beside(others);
}

double whole(double v)
{
    return std::floor(v + 0.5);
}

}

Spot landing(double width, double height, Spot held, const std::vector<Box> &others,
             const std::vector<Box> &avoiding)
{
    if (others.empty())
        return {0, 0};
    const Spot spot = nearestFree(width, height, held, others, avoiding);
    return {whole(spot.x), whole(spot.y)};
}

}
