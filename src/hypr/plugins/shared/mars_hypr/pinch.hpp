// mars_hypr: pinching into the workspace overview: the card grid, the camera, the fingers' hold, the settle and the state mars-pinch shares with the shell. Plain maths, shared with the shell.
#pragma once

#include "throw.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <numbers>
#include <string>
#include <vector>

#pragma GCC visibility push(hidden)

namespace mars_hypr::pinch {

    constexpr double PAD           = 64;
    constexpr double GAP           = 40;
    constexpr double LABEL         = 40;
    constexpr double CORNER        = 14;
    constexpr double WIDER_BY      = 0.5;
    constexpr double HELD_BACK     = 0.85;
    constexpr double STRETCH       = 0.25;
    constexpr double STRETCH_MOST  = 1.12;
    constexpr double OPEN_AT       = 0.35;
    constexpr double CLOSE_AT      = 0.65;
    constexpr double FLICK         = 3.0;
    constexpr double OPEN_MS       = 260;
    constexpr double CLOSE_MS      = 240;
    constexpr double SHORTEST_MS   = 120;
    constexpr double PACE          = 1.5;
    constexpr double PAGE_RESPONSE = 0.28;
    constexpr int    PERSISTENT    = 5;

    constexpr uint32_t STATE_VERSION = 2;

    enum class ePhase : uint32_t {
        IDLE           = 0,
        HELD           = 1,
        OPENING        = 2,
        CLOSING        = 3,
        OPEN           = 4,
        SPREAD_HELD    = 5,
        SPREAD_ENTER   = 6,
        SPREAD_REOPEN  = 7,
    };

    struct SData {
        uint32_t version   = STATE_VERSION;
        uint32_t serial    = 0;
        ePhase   phase     = ePhase::IDLE;
        uint32_t handedOff = 0;
        double   z         = 0;
        SVec     from;
        SVec     at;
        int64_t  releaseNs = 0;
        double   settleMs  = 0;
        double   gripFrom  = 0;
        char     monitor[32] = {};
    };

    struct SShared {
        std::atomic<uint32_t> seq{0};
        uint32_t              pad0 = 0;
        SData                 data;
    };

    static_assert(std::atomic<uint32_t>::is_always_lock_free);
    constexpr size_t STATE_BYTES = 4096;
    static_assert(sizeof(SShared) <= STATE_BYTES);

    inline std::string statePath() {
        const char* runtime = std::getenv("XDG_RUNTIME_DIR");
        return std::string(runtime && *runtime ? runtime : "/tmp") + "/mars-pinch.state";
    }

    inline void publish(SShared& shared, const SData& data) {
        const uint32_t SEQ = shared.seq.load(std::memory_order_relaxed);
        shared.seq.store(SEQ + 1, std::memory_order_relaxed);
        std::atomic_thread_fence(std::memory_order_release);
        std::memcpy(static_cast<void*>(&shared.data), &data, sizeof(SData));
        shared.seq.store(SEQ + 2, std::memory_order_release);
    }

    inline bool read(const SShared& shared, SData& out) {
        for (int tries = 0; tries < 64; ++tries) {
            const uint32_t BEFORE = shared.seq.load(std::memory_order_acquire);
            if (BEFORE & 1)
                continue;
            std::memcpy(&out, static_cast<const void*>(&shared.data), sizeof(SData));
            std::atomic_thread_fence(std::memory_order_acquire);
            if (shared.seq.load(std::memory_order_relaxed) == BEFORE)
                return out.version == STATE_VERSION;
        }
        return false;
    }

    inline int64_t nowNs() {
        return std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
    }

    inline double cardWidth(int count, int columns, double width, double height, double aspect) {
        const int    ROWS      = (count + columns - 1) / columns;
        const double BY_WIDTH  = (width - 2 * PAD - (columns - 1) * GAP) / columns;
        const double BY_HEIGHT = (height - 2 * PAD - ROWS * LABEL - (ROWS - 1) * GAP) / ROWS * aspect;
        return std::min(BY_WIDTH, BY_HEIGHT);
    }

    struct SGrid {
        std::vector<SRect> rects;
        int                columns = 1;
    };

    inline SGrid grid(int count, double width, double height, double aspect) {
        SGrid out;
        if (count <= 0 || width <= 0 || height <= 0 || aspect <= 0)
            return out;
        double cardW = cardWidth(count, 1, width, height, aspect);
        for (int tried = 2; tried <= count; ++tried)
            if (const double W = cardWidth(count, tried, width, height, aspect); W > cardW + WIDER_BY) {
                cardW       = W;
                out.columns = tried;
            }
        const int    ROWS  = (count + out.columns - 1) / out.columns;
        const double CARDH = cardW / aspect;
        const double TOP   = (height - (ROWS * (CARDH + LABEL) + (ROWS - 1) * GAP)) / 2;
        for (int i = 0; i < count; ++i) {
            const int    ROW    = i / out.columns;
            const int    COLUMN = i % out.columns;
            const int    IN_ROW = std::min(out.columns, count - ROW * out.columns);
            const double LEFT   = (width - (IN_ROW * cardW + (IN_ROW - 1) * GAP)) / 2;
            out.rects.push_back({LEFT + COLUMN * (cardW + GAP), TOP + ROW * (CARDH + LABEL + GAP), cardW, CARDH});
        }
        return out;
    }

    inline double stretched(double raw) {
        if (raw <= 1)
            return std::max(0.0, raw);
        return std::min(STRETCH_MOST, 1 + (raw - 1) * STRETCH);
    }

    inline double slotWeight(double z) {
        const double HELD_UNTIL = 0.2;
        const double S          = std::clamp((z - HELD_UNTIL) / (1 - HELD_UNTIL), 0.0, 1.0);
        return S * S * (3 - 2 * S);
    }

    struct SCamera {
        double lens   = 1;
        SVec   shift;
    };

    inline SCamera camera(const SRect& slot, double width, double height, double z, double grip) {
        SCamera    cam;
        cam.lens            = (width + (slot.w - width) * z) / std::max(1.0, slot.w);
        const double DROP   = slot.y + slot.h / 2 - height / 2;
        const double ABOVE  = std::max(0.0, DROP) * HELD_BACK * z * grip;
        cam.shift           = {slot.x * z - slot.x * cam.lens, slot.y * z - slot.y * cam.lens - ABOVE};
        return cam;
    }

    inline SVec holdOffset(double z, double fade, const SVec& from, const SVec& at, const SRect& slot, double width, double height, double grip) {
        const double KEEP = (1 - slotWeight(z)) * fade;
        if (KEEP <= 0)
            return {};
        const SCamera CAM   = camera(slot, width, height, z, grip);
        const double  SCALE = slot.w * CAM.lens / width;
        const SVec    HELD  = from * (1 - SCALE) + (at - from);
        const SVec    ALONG = {slot.x * CAM.lens + CAM.shift.x, slot.y * CAM.lens + CAM.shift.y};
        return (HELD - ALONG) * KEEP;
    }

    inline SRect placed(const SRect& r, const SCamera& cam, const SVec& offset) {
        return {r.x * cam.lens + cam.shift.x + offset.x, r.y * cam.lens + cam.shift.y + offset.y, r.w * cam.lens, r.h * cam.lens};
    }

    inline double corner(double z, double lens) {
        return CORNER * z * lens;
    }

    inline double easeOutQuart(double t) {
        return 1 - std::pow(1 - t, 4);
    }

    inline double openMs(double z) {
        return std::max(SHORTEST_MS, OPEN_MS * std::min(1.0, std::abs(1 - z) * PACE));
    }

    inline double closeMs(double z) {
        return std::max(SHORTEST_MS, CLOSE_MS * std::min(1.0, z * PACE));
    }

    inline double settleProgress(const SData& d, int64_t now) {
        if (d.settleMs <= 0)
            return 1;
        return std::clamp(double(now - d.releaseNs) / 1e6 / d.settleMs, 0.0, 1.0);
    }

    inline double zoomAt(const SData& d, int64_t now) {
        switch (d.phase) {
            case ePhase::OPENING:
            case ePhase::SPREAD_REOPEN: return d.z + (1 - d.z) * easeOutQuart(settleProgress(d, now));
            case ePhase::CLOSING:
            case ePhase::SPREAD_ENTER: return d.z * (1 - easeOutQuart(settleProgress(d, now)));
            case ePhase::OPEN: return 1;
            case ePhase::IDLE: return 0;
            default: return d.z;
        }
    }

    inline bool settled(const SData& d, int64_t now) {
        return settleProgress(d, now) >= 1;
    }

    inline double fadeAt(const SData& d, double z) {
        if (d.phase == ePhase::CLOSING)
            return d.z > 0 ? std::clamp(z / d.z, 0.0, 1.0) : 0;
        return 1;
    }

    inline double pageSpringRemaining(double seconds) {
        const double W = 2 * std::numbers::pi / PAGE_RESPONSE;
        const double T = std::max(0.0, seconds);
        return (1 + W * T) * std::exp(-W * T);
    }

    inline double gripAt(const SData& d, int64_t now) {
        switch (d.phase) {
            case ePhase::HELD: return 1;
            case ePhase::OPENING:
            case ePhase::OPEN:
            case ePhase::CLOSING: return d.gripFrom * pageSpringRemaining(double(now - d.releaseNs) / 1e9);
            default: return 0;
        }
    }

    inline void settle(SData& d, ePhase phase, double settleMs, int64_t now) {
        d.gripFrom  = gripAt(d, now);
        d.phase     = phase;
        d.settleMs  = settleMs;
        d.releaseNs = now;
    }

    struct SSlot {
        int index = 0;
        int count = 0;
    };

    inline SSlot slotOf(std::vector<int> here, const std::vector<int>& elsewhere, int active) {
        for (int n = 1; n <= PERSISTENT; ++n)
            if (std::find(elsewhere.begin(), elsewhere.end(), n) == elsewhere.end())
                here.push_back(n);
        here.push_back(active);
        std::erase_if(here, [](int n) { return n <= 0; });
        std::sort(here.begin(), here.end());
        here.erase(std::unique(here.begin(), here.end()), here.end());
        return {.index = int(std::find(here.begin(), here.end(), active) - here.begin()), .count = int(here.size()) + 1};
    }

}

#pragma GCC visibility pop
