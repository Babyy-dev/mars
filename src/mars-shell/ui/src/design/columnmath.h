#pragma once

namespace columns {

struct Limits {
    double least, most, rowRoom;
};

double fit(double longestName, const Limits &limits);

double clamped(double wanted, const Limits &limits);

}
