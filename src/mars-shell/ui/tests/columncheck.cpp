#include <cstdio>

#include "design/columnmath.h"

namespace {

const columns::Limits limits{150, 420, 78};

struct Case {
    const char *name;
    double (*measure)(double, const columns::Limits &);
    double given, want;
};

const Case cases[] = {
    {"a short name fits to the least", columns::fit, 10, 150},
    {"a name fits with its row room", columns::fit, 100.2, 179},
    {"a long name stops at the most", columns::fit, 500, 420},
    {"a drag narrower than the least stops there", columns::clamped, 40, 150},
    {"a drag inside the range rounds to a pixel", columns::clamped, 233.6, 234},
    {"a drag wider than the most stops there", columns::clamped, 900, 420},
};

}

int main()
{
    int wrong = 0;
    for (const Case &each : cases) {
        const double got = each.measure(each.given, limits);
        if (got != each.want) {
            ++wrong;
            std::printf("DIFF %s: %.1f gave %.1f, want %.1f\n", each.name, each.given, got, each.want);
        }
    }
    std::printf("%zu cases, %d differ\n", sizeof cases / sizeof cases[0], wrong);
    return wrong ? 1 : 0;
}
