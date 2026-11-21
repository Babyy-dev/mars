#include <cstdio>
#include <vector>

#include "arrangement/snapmath.h"

int main()
{
    double width, height, heldX, heldY;
    int count;
    while (std::scanf("%lf %lf %lf %lf %d", &width, &height, &heldX, &heldY, &count) == 5) {
        std::vector<arrangement::Box> others(count);
        for (arrangement::Box &other : others)
            std::scanf("%lf %lf %lf %lf", &other.x, &other.y, &other.width, &other.height);
        const arrangement::Spot spot = arrangement::landing(width, height, {heldX, heldY}, others, {});
        std::printf("%.0f %.0f\n", spot.x, spot.y);
    }
}
