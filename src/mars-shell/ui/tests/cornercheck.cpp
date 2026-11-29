#include <algorithm>
#include <cstdio>

#include "design/cornermath.h"

int main()
{
    double width, height, radius;
    while (std::scanf("%lf %lf %lf", &width, &height, &radius) == 3) {
        const double power = corners::power(radius, std::min(width, height) / 2);
        for (int row = 0; row < int(radius); ++row)
            std::printf("%.3f ", corners::rowInset(radius, power, radius - (row + 0.5)));
        std::printf("\n");
    }
}
