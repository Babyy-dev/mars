// mars_hypr: where something thrown comes to rest: it glides on by the hand's speed, or parks against the edge or in the corner it was thrown at. Plain maths, shared with the shell.
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <optional>

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    struct SVec {
        double x = 0;
        double y = 0;

        SVec operator+(const SVec& other) const {
            return {x + other.x, y + other.y};
        }
        SVec operator-(const SVec& other) const {
            return {x - other.x, y - other.y};
        }
        SVec operator*(double scale) const {
            return {x * scale, y * scale};
        }
        double length() const {
            return std::hypot(x, y);
        }
    };

    struct SRect {
        double x = 0;
        double y = 0;
        double w = 0;
        double h = 0;
    };

    enum class eAim : uint8_t {
        DROP,
        GLIDE,
        PARK,
    };

    enum class eParkPlace : uint8_t {
        LEFT,
        RIGHT,
        TOP,
        BOTTOM,
        TOP_LEFT,
        TOP_RIGHT,
        BOTTOM_LEFT,
        BOTTOM_RIGHT,
    };

    struct SParkSpot {
        eParkPlace place  = eParkPlace::LEFT;
        double     height = 0;
        double     stop   = 0.5;
    };

    struct SAimParams {
        double throwSpeed = 500;
        double carry      = 0.30;
        double corner     = 0.15;
        double side       = 0.25;
    };

    struct SAim {
        eAim      kind = eAim::DROP;
        SVec      rest;
        SParkSpot spot = {};
    };

    inline constexpr double THROW_OVERSHOOT_PX = 24;

    namespace throw_detail {

        struct SRange {
            double x0 = 0, x1 = 0, y0 = 0, y1 = 0;
        };

        struct SHit {
            eParkPlace edge = eParkPlace::LEFT;
            double     time = 0;
        };

        inline SRange rangeFor(const SVec& size, const SRect& area) {
            return {
                .x0 = area.x,
                .x1 = std::max(area.x, area.x + area.w - size.x),
                .y0 = area.y,
                .y1 = std::max(area.y, area.y + area.h - size.y),
            };
        }

        inline bool inside(const SVec& p, const SRange& r) {
            return p.x >= r.x0 && p.x <= r.x1 && p.y >= r.y0 && p.y <= r.y1;
        }

        inline eParkPlace cornerOf(bool top, bool left) {
            if (top)
                return left ? eParkPlace::TOP_LEFT : eParkPlace::TOP_RIGHT;
            return left ? eParkPlace::BOTTOM_LEFT : eParkPlace::BOTTOM_RIGHT;
        }

        inline std::optional<SHit> firstEdge(const SVec& from, const SVec& v, const SRange& r) {
            std::optional<SHit> best;
            const auto          CONSIDER = [&best](eParkPlace edge, double time) {
                if (!best || time < best->time)
                    best = SHit{.edge = edge, .time = time};
            };
            if (v.x < 0)
                CONSIDER(eParkPlace::LEFT, (r.x0 - from.x) / v.x);
            else if (v.x > 0)
                CONSIDER(eParkPlace::RIGHT, (r.x1 - from.x) / v.x);
            if (v.y < 0)
                CONSIDER(eParkPlace::TOP, (r.y0 - from.y) / v.y);
            else if (v.y > 0)
                CONSIDER(eParkPlace::BOTTOM, (r.y1 - from.y) / v.y);
            return best;
        }

        inline SParkSpot sideSpot(eParkPlace edge, const SVec& crossing, const SVec& v, bool pastY, const SRange& r, const SAimParams& params) {
            const double FRACTION = (crossing.y - r.y0) / std::max(r.y1 - r.y0, 1.0);
            const bool   LEFT     = edge == eParkPlace::LEFT;
            if (FRACTION <= params.corner || (pastY && v.y < 0))
                return {.place = cornerOf(true, LEFT)};
            if (FRACTION >= 1 - params.corner || (pastY && v.y > 0))
                return {.place = cornerOf(false, LEFT)};
            return {.place = edge, .height = crossing.y};
        }

        inline double nearestStop(double centre, double width, double side) {
            const std::array<double, 3> STOPS = {side, 0.5, 1 - side};
            double                      best  = STOPS[0];
            for (const double STOP : STOPS) {
                if (std::abs(STOP * width - centre) < std::abs(best * width - centre))
                    best = STOP;
            }
            return best;
        }

        inline SParkSpot endSpot(eParkPlace edge, const SVec& crossing, const SVec& v, bool pastX, const SVec& size, const SRect& area, const SRange& r,
                                 const SAimParams& params) {
            const double FRACTION = (crossing.x - r.x0) / std::max(r.x1 - r.x0, 1.0);
            const bool   TOP      = edge == eParkPlace::TOP;
            if (FRACTION <= params.corner || (pastX && v.x < 0))
                return {.place = cornerOf(TOP, true)};
            if (FRACTION >= 1 - params.corner || (pastX && v.x > 0))
                return {.place = cornerOf(TOP, false)};
            return {.place = edge, .stop = nearestStop(crossing.x + size.x / 2 - area.x, area.w, params.side)};
        }

    }

    inline SVec restFor(const SParkSpot& spot, const SVec& size, const SRect& area) {
        const auto R = throw_detail::rangeFor(size, area);
        switch (spot.place) {
            case eParkPlace::LEFT: return {R.x0, std::clamp(spot.height, R.y0, R.y1)};
            case eParkPlace::RIGHT: return {R.x1, std::clamp(spot.height, R.y0, R.y1)};
            case eParkPlace::TOP: return {std::clamp(area.x + spot.stop * area.w - size.x / 2, R.x0, R.x1), R.y0};
            case eParkPlace::BOTTOM: return {std::clamp(area.x + spot.stop * area.w - size.x / 2, R.x0, R.x1), R.y1};
            case eParkPlace::TOP_LEFT: return {R.x0, R.y0};
            case eParkPlace::TOP_RIGHT: return {R.x1, R.y0};
            case eParkPlace::BOTTOM_LEFT: return {R.x0, R.y1};
            case eParkPlace::BOTTOM_RIGHT: return {R.x1, R.y1};
        }
        return {R.x0, R.y0};
    }

    inline SAim aim(const SRect& thrown, const SVec& velocity, const SRect& area, const SAimParams& params) {
        if (velocity.length() < params.throwSpeed)
            return {};

        const SVec SIZE{thrown.w, thrown.h};
        const SVec FROM{thrown.x, thrown.y};
        const auto R         = throw_detail::rangeFor(SIZE, area);
        const SVec PROJECTED = FROM + velocity * params.carry;
        if (throw_detail::inside(PROJECTED, R))
            return {.kind = eAim::GLIDE, .rest = PROJECTED};

        const SVec CLAMPED{std::clamp(FROM.x, R.x0, R.x1), std::clamp(FROM.y, R.y0, R.y1)};
        const auto HIT = throw_detail::firstEdge(CLAMPED, velocity, R);
        if (!HIT)
            return {};

        const SVec CROSSING = CLAMPED + velocity * HIT->time;
        const bool PAST_X   = PROJECTED.x < R.x0 || PROJECTED.x > R.x1;
        const bool PAST_Y   = PROJECTED.y < R.y0 || PROJECTED.y > R.y1;
        const bool SIDE     = HIT->edge == eParkPlace::LEFT || HIT->edge == eParkPlace::RIGHT;
        const auto SPOT     = SIDE ? throw_detail::sideSpot(HIT->edge, CROSSING, velocity, PAST_Y, R, params) : throw_detail::endSpot(HIT->edge, CROSSING, velocity, PAST_X, SIZE, area, R, params);
        return {.kind = eAim::PARK, .rest = restFor(SPOT, SIZE, area), .spot = SPOT};
    }

}

#pragma GCC visibility pop
