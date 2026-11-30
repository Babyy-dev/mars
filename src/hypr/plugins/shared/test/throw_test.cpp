// mars_hypr: unit tests for where a throw comes to rest (aim, restFor) and how fast it was let go (CReleaseSpeed); make -C ../mars-fling2snap test.
#include "../mars_hypr/release_speed.hpp"
#include "../mars_hypr/throw.hpp"

#include <cmath>
#include <cstdio>
#include <string>

using namespace mars_hypr;

namespace {

    const SRect      AREA{0, 40, 1000, 760};
    const SAimParams PARAMS{.throwSpeed = 500, .carry = 0.30, .corner = 0.15, .side = 0.25};
    int              g_failures = 0;
    int              g_checks   = 0;

    const char* kindName(eAim kind) {
        switch (kind) {
            case eAim::DROP: return "drop";
            case eAim::GLIDE: return "glide";
            case eAim::PARK: return "park";
        }
        return "?";
    }

    const char* placeName(eParkPlace place) {
        switch (place) {
            case eParkPlace::LEFT: return "left";
            case eParkPlace::RIGHT: return "right";
            case eParkPlace::TOP: return "top";
            case eParkPlace::BOTTOM: return "bottom";
            case eParkPlace::TOP_LEFT: return "top-left";
            case eParkPlace::TOP_RIGHT: return "top-right";
            case eParkPlace::BOTTOM_LEFT: return "bottom-left";
            case eParkPlace::BOTTOM_RIGHT: return "bottom-right";
        }
        return "?";
    }

    bool near(double a, double b) {
        return std::abs(a - b) < 1e-6;
    }

    void fail(const std::string& name, const std::string& why) {
        g_failures++;
        std::printf("FAIL %s: %s\n", name.c_str(), why.c_str());
    }

    void expectRest(const std::string& name, const SVec& rest, const SVec& want) {
        g_checks++;
        if (!near(rest.x, want.x) || !near(rest.y, want.y))
            fail(name, "rest " + std::to_string(rest.x) + "," + std::to_string(rest.y) + " wanted " + std::to_string(want.x) + "," + std::to_string(want.y));
    }

    SAim throwBox(const SRect& box, const SVec& v, const SAimParams& params = PARAMS) {
        return aim(box, v, AREA, params);
    }

    void expectDrop(const std::string& name, const SAim& got) {
        g_checks++;
        if (got.kind != eAim::DROP)
            fail(name, std::string{"got "} + kindName(got.kind) + ", wanted drop");
    }

    void expectGlide(const std::string& name, const SAim& got, const SVec& rest) {
        g_checks++;
        if (got.kind != eAim::GLIDE) {
            fail(name, std::string{"got "} + kindName(got.kind) + ", wanted glide");
            return;
        }
        expectRest(name, got.rest, rest);
    }

    void expectPark(const std::string& name, const SAim& got, eParkPlace place, const SVec& rest) {
        g_checks++;
        if (got.kind != eAim::PARK) {
            fail(name, std::string{"got "} + kindName(got.kind) + ", wanted park");
            return;
        }
        if (got.spot.place != place) {
            fail(name, std::string{"parked "} + placeName(got.spot.place) + ", wanted " + placeName(place));
            return;
        }
        expectRest(name, got.rest, rest);
    }

    void dropsAndGlides() {
        expectDrop("slow release drops", throwBox({400, 300, 200, 100}, {300, 0}));
        expectDrop("just under throw speed drops", throwBox({400, 300, 200, 100}, {300, 399}));
        expectGlide("short throw glides", throwBox({400, 300, 200, 100}, {600, 0}), {580, 300});
        expectGlide("diagonal glide", throwBox({400, 300, 200, 100}, {-600, 500}), {220, 450});
        expectGlide("projection on the edge still glides", throwBox({150, 300, 200, 100}, {-500, 0}), {0, 300});
    }

    void sideEdges() {
        expectPark("left edge", throwBox({400, 300, 200, 100}, {-2000, 0}), eParkPlace::LEFT, {0, 300});
        expectPark("right edge", throwBox({400, 300, 200, 100}, {2000, 0}), eParkPlace::RIGHT, {800, 300});
        expectPark("left edge keeps the crossing height", throwBox({400, 300, 200, 100}, {-2000, 500}), eParkPlace::LEFT, {0, 400});
        expectPark("right edge, slanted", throwBox({400, 300, 200, 100}, {2500, 1300}), eParkPlace::RIGHT, {800, 508});
    }

    void endEdges() {
        expectPark("top, middle stop", throwBox({400, 300, 200, 100}, {0, -2000}), eParkPlace::TOP, {400, 40});
        expectPark("top, left stop", throwBox({200, 300, 200, 100}, {0, -2000}), eParkPlace::TOP, {150, 40});
        expectPark("top, right stop", throwBox({560, 300, 200, 100}, {0, -2000}), eParkPlace::TOP, {650, 40});
        expectPark("bottom, middle stop", throwBox({400, 300, 200, 100}, {0, 2000}), eParkPlace::BOTTOM, {400, 700});
        expectPark("bottom, left stop", throwBox({200, 300, 200, 100}, {0, 2000}), eParkPlace::BOTTOM, {150, 700});
        expectPark("bottom, right stop", throwBox({560, 300, 200, 100}, {0, 2000}), eParkPlace::BOTTOM, {650, 700});
    }

    void cornersByFraction() {
        expectPark("left edge near the top", throwBox({400, 80, 200, 100}, {-2000, 0}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("left edge near the bottom", throwBox({400, 680, 200, 100}, {-2000, 0}), eParkPlace::BOTTOM_LEFT, {0, 700});
        expectPark("right edge near the top", throwBox({400, 60, 200, 100}, {2000, 0}), eParkPlace::TOP_RIGHT, {800, 40});
        expectPark("right edge near the bottom", throwBox({400, 690, 200, 100}, {2000, 0}), eParkPlace::BOTTOM_RIGHT, {800, 700});
        expectPark("top edge near the left", throwBox({80, 300, 200, 100}, {0, -2000}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("top edge near the right", throwBox({720, 300, 200, 100}, {0, -2000}), eParkPlace::TOP_RIGHT, {800, 40});
        expectPark("bottom edge near the left", throwBox({80, 300, 200, 100}, {0, 2000}), eParkPlace::BOTTOM_LEFT, {0, 700});
        expectPark("bottom edge near the right", throwBox({720, 300, 200, 100}, {0, 2000}), eParkPlace::BOTTOM_RIGHT, {800, 700});
    }

    void cornersByOvershoot() {
        expectPark("left hit, overshooting up", throwBox({400, 600, 200, 100}, {-2500, -2000}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("left hit, overshooting down", throwBox({400, 140, 200, 100}, {-2500, 2000}), eParkPlace::BOTTOM_LEFT, {0, 700});
        expectPark("right hit, overshooting up", throwBox({400, 600, 200, 100}, {2500, -2000}), eParkPlace::TOP_RIGHT, {800, 40});
        expectPark("right hit, overshooting down", throwBox({400, 300, 200, 100}, {2500, 1500}), eParkPlace::BOTTOM_RIGHT, {800, 700});
        expectPark("top hit, overshooting left", throwBox({400, 300, 200, 100}, {-1500, -2000}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("top hit, overshooting right", throwBox({400, 300, 200, 100}, {1500, -2000}), eParkPlace::TOP_RIGHT, {800, 40});
        expectPark("bottom hit, overshooting left", throwBox({500, 300, 200, 100}, {-1700, 2000}), eParkPlace::BOTTOM_LEFT, {0, 700});
        expectPark("bottom hit, overshooting right", throwBox({300, 300, 200, 100}, {1700, 2000}), eParkPlace::BOTTOM_RIGHT, {800, 700});
    }

    void ties() {
        expectPark("tie at the range's corner", throwBox({400, 300, 200, 100}, {-2000, -1300}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("tie goes to the side edge", throwBox({0, 40, 200, 760}, {-2000, 2000}), eParkPlace::TOP_LEFT, {0, 40});
    }

    void hangingOff() {
        expectPark("off the top, thrown left", throwBox({400, -50, 200, 100}, {-2000, 0}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("off the top, thrown right", throwBox({400, -50, 200, 100}, {2000, 0}), eParkPlace::TOP_RIGHT, {800, 40});
        expectPark("off the bottom, thrown right", throwBox({400, 750, 200, 100}, {2000, 0}), eParkPlace::BOTTOM_RIGHT, {800, 700});
    }

    void fractionAgainstOvershoot() {
        expectPark("near the top, overshooting down", throwBox({20, 60, 200, 100}, {-2000, 2200}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("near the bottom, overshooting up", throwBox({20, 640, 200, 100}, {-2000, -2200}), eParkPlace::TOP_LEFT, {0, 40});
    }

    void oversizedWindows() {
        expectGlide("wider than the area glides on its row", throwBox({0, 300, 1200, 100}, {0, 600}), {0, 480});
        expectPark("wider than the area parks at the left", throwBox({-100, 300, 1200, 100}, {0, -2000}), eParkPlace::TOP_LEFT, {0, 40});
        expectPark("taller than the area parks at the top", throwBox({400, 0, 200, 900}, {-2000, 0}), eParkPlace::TOP_LEFT, {0, 40});
    }

    void degenerate() {
        SAimParams still = PARAMS;
        still.throwSpeed = 0;
        expectDrop("no speed and no edge to reach drops", throwBox({-50, 300, 200, 100}, {0, 0}, still));
    }

    void reparks() {
        const SRect GAPLESS{16, 56, 968, 728};
        const SVec  SIZE{200, 100};
        expectRest("left edge re-park keeps the height", restFor({.place = eParkPlace::LEFT, .height = 300}, SIZE, GAPLESS), {16, 300});
        expectRest("left edge re-park clamps the height", restFor({.place = eParkPlace::LEFT, .height = 20}, SIZE, GAPLESS), {16, 56});
        expectRest("right edge re-park", restFor({.place = eParkPlace::RIGHT, .height = 300}, SIZE, GAPLESS), {784, 300});
        expectRest("top stop re-park follows the width", restFor({.place = eParkPlace::TOP, .stop = 0.25}, SIZE, GAPLESS), {158, 56});
        expectRest("bottom stop re-park", restFor({.place = eParkPlace::BOTTOM, .stop = 0.75}, SIZE, GAPLESS), {642, 684});
        expectRest("corner re-park", restFor({.place = eParkPlace::BOTTOM_RIGHT}, SIZE, GAPLESS), {784, 684});
    }

    CReleaseSpeed steadyHand(const SVec& perSecond, int samples, double everySeconds) {
        CReleaseSpeed speed;
        for (int i = 0; i < samples; i++)
            speed.add(perSecond * (i * everySeconds), i * everySeconds);
        return speed;
    }

    void releaseSpeeds() {
        const double LAST = 9 * 0.008;
        expectRest("steady hand keeps its speed", steadyHand({1200, -300}, 10, 0.008).at(LAST), {1200, -300});
        expectRest("a pause before letting go is no throw", steadyHand({1200, 0}, 10, 0.008).at(LAST + 0.1), {0, 0});
        expectRest("one sample is no throw", steadyHand({1200, 0}, 1, 0.008).at(0), {0, 0});
        expectRest("a flick past the fastest is capped", steadyHand({20000, 0}, 10, 0.008).at(LAST), {CReleaseSpeed::MAX_SPEED, 0});
    }

}

int main() {
    dropsAndGlides();
    sideEdges();
    endEdges();
    cornersByFraction();
    cornersByOvershoot();
    ties();
    hangingOff();
    fractionAgainstOvershoot();
    oversizedWindows();
    degenerate();
    reparks();
    releaseSpeeds();
    std::printf("%d of %d checks passed\n", g_checks - g_failures, g_checks);
    return g_failures == 0 ? 0 : 1;
}
