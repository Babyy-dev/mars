#pragma once

#include <vector>

namespace arrangement {

struct Spot {
    double x, y;
};

struct Box {
    double x, y, width, height;
};

Spot landing(double width, double height, Spot held, const std::vector<Box> &others,
             const std::vector<Box> &avoiding);

}
