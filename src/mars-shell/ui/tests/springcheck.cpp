#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <string>
#include <vector>

namespace motion {
bool step(double &value, double &speed, double target, double k, double c, double dt);
void stiffness(double response, double damping, double &k, double &c);
}

int main(int argc, char **argv)
{
    struct F { std::string name; double r, d; };
    std::vector<F> feels;
    for (int i = 1; i + 2 < argc; i += 3)
        feels.push_back({argv[i], std::atof(argv[i + 1]), std::atof(argv[i + 2])});
    for (double hz : {120.0, 60.0}) {
        for (const F &f : feels) {
            double k, c, x = 0, v = 0, peak = 0, t = 0;
            motion::stiffness(f.r, f.d, k, c);
            double at[4] = {0, 0, 0, 0};
            const double marks[4] = {0.05, 0.1, 0.2, 0.3};
            bool first = true;
            while (true) {
                const double dt = first ? 1.0 / 60 : 1.0 / hz;
                first = false;
                const bool moving = motion::step(x, v, 1.0, k, c, dt);
                t += dt;
                for (int i = 0; i < 4; ++i)
                    if (at[i] == 0 && t >= marks[i] - 1e-9)
                        at[i] = x;
                peak = std::fmax(peak, x);
                if (!moving || t > 5)
                    break;
            }
            std::printf("%g %s %.2f %.0f %.5f %.5f %.5f %.5f\n", hz, f.name.c_str(), (peak - 1) * 100, t * 1000,
                        at[0], at[1], at[2], at[3]);
        }
    }
}
