// mars_hypr: unit tests for pinching into the overview (grid, zoom, grip, fade, hold, the shared state, the card order); make -C ../mars-pinch test.
#include "../mars_hypr/pinch.hpp"

#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

using namespace mars_hypr;
using namespace mars_hypr::pinch;

namespace {

    constexpr int64_t MS         = 1'000'000;
    constexpr int64_t RELEASE_AT = 5'000 * MS;
    constexpr double  SCREEN_W   = 1800;
    constexpr double  SCREEN_H   = 1125;

    int g_failures = 0;
    int g_checks   = 0;

    bool near(double a, double b, double within = 1e-9) {
        return std::abs(a - b) < within;
    }

    void expect(const std::string& name, bool ok, const std::string& why = "") {
        g_checks++;
        if (ok)
            return;
        g_failures++;
        std::printf("FAIL %s%s%s\n", name.c_str(), why.empty() ? "" : ": ", why.c_str());
    }

    void expectNear(const std::string& name, double got, double want, double within = 1e-9) {
        expect(name, near(got, want, within), "got " + std::to_string(got) + " wanted " + std::to_string(want));
    }

    struct SOldGrid {
        std::vector<SRect> rects;
        int                columns = 1;
    };

    double oldCardWidth(int count, int columns, double width, double height, double aspect) {
        const int    rows     = (count + columns - 1) / columns;
        const double byWidth  = (width - 2 * PAD - (columns - 1) * GAP) / columns;
        const double byHeight = (height - 2 * PAD - rows * LABEL - (rows - 1) * GAP) / rows * aspect;
        return std::min(byWidth, byHeight);
    }

    SOldGrid oldCardGrid(int count, double width, double height, double aspect) {
        SOldGrid out;
        double   cardW = oldCardWidth(count, 1, width, height, aspect);
        for (int tried = 2; tried <= count; ++tried)
            if (const double w = oldCardWidth(count, tried, width, height, aspect); w > cardW + 0.5) {
                cardW       = w;
                out.columns = tried;
            }
        const int    rows  = (count + out.columns - 1) / out.columns;
        const double cardH = cardW / aspect;
        const double top   = (height - (rows * (cardH + LABEL) + (rows - 1) * GAP)) / 2;
        for (int i = 0; i < count; ++i) {
            const int    row    = i / out.columns;
            const int    column = i % out.columns;
            const int    inRow  = std::min(out.columns, count - row * out.columns);
            const double left   = (width - (inRow * cardW + (inRow - 1) * GAP)) / 2;
            out.rects.push_back({left + column * (cardW + GAP), top + row * (cardH + LABEL + GAP), cardW, cardH});
        }
        return out;
    }

    void gridMatchesTheShellsOldCardGrid() {
        const double SIZES[][2] = {{1920, 1080}, {1800, 1125}, {1280, 800}, {3440, 1440}, {1080, 1920}};
        for (const auto& size : SIZES)
            for (int count : {1, 2, 3, 6, 7, 10, 13}) {
                const std::string NAME = "grid " + std::to_string(int(size[0])) + "x" + std::to_string(int(size[1])) + " count " + std::to_string(count);
                const SGrid       GOT  = grid(count, size[0], size[1], size[0] / size[1]);
                const SOldGrid    WANT = oldCardGrid(count, size[0], size[1], size[0] / size[1]);
                expect(NAME + " columns", GOT.columns == WANT.columns, std::to_string(GOT.columns) + " vs " + std::to_string(WANT.columns));
                expect(NAME + " cards", GOT.rects.size() == WANT.rects.size());
                for (size_t i = 0; i < std::min(GOT.rects.size(), WANT.rects.size()); ++i) {
                    const SRect& g = GOT.rects[i];
                    const SRect& w = WANT.rects[i];
                    expect(NAME + " card " + std::to_string(i), near(g.x, w.x) && near(g.y, w.y) && near(g.w, w.w) && near(g.h, w.h));
                }
            }
        expect("grid of none is empty", grid(0, 1920, 1080, 16.0 / 9).rects.empty());
    }

    SData held(double z) {
        SData d;
        d.phase = ePhase::HELD;
        d.z     = z;
        d.from  = {700, 400};
        d.at    = {760, 380};
        return d;
    }

    struct SLook {
        double zoom = 0;
        double grip = 0;
        double fade = 0;
    };

    SLook lookAt(const SData& d, int64_t now) {
        const double ZOOM = zoomAt(d, now);
        return {ZOOM, gripAt(d, now), fadeAt(d, ZOOM)};
    }

    void expectSameLook(const std::string& name, const SLook& before, const SLook& after) {
        expectNear(name + " zoom", after.zoom, before.zoom);
        expectNear(name + " grip", after.grip, before.grip);
        expectNear(name + " fade", after.fade, before.fade);
    }

    void settleAndLook(SData& d, ePhase phase, double ms, int64_t now) {
        const SLook BEFORE = lookAt(d, now);
        settle(d, phase, ms, now);
        expectSameLook("into phase " + std::to_string(int(phase)), BEFORE, lookAt(d, now));
    }

    void openingThenUnclaimedCloseIsContinuous() {
        SData d = held(0.55);
        settleAndLook(d, ePhase::OPENING, openMs(d.z), RELEASE_AT);
        expectNear("held grip carried into opening", d.gripFrom, 1);

        const int64_t OPENED      = RELEASE_AT + int64_t(d.settleMs * MS);
        const SLook   OPENING_END = lookAt(d, OPENED);
        expectNear("opening ends at zoom 1", OPENING_END.zoom, 1);
        d.phase = ePhase::OPEN;
        expectSameLook("opening to open", OPENING_END, lookAt(d, OPENED));
        expect("open keeps the grip falling", gripAt(d, OPENED + 50 * MS) < gripAt(d, OPENED));

        const int64_t TIMED_OUT = OPENED + 1500 * MS;
        d.z                     = 1;
        settleAndLook(d, ePhase::CLOSING, closeMs(1), TIMED_OUT);
        expectNear("unclaimed close starts from the open zoom", zoomAt(d, TIMED_OUT), 1);
        expectNear("unclaimed close lands on the screen", zoomAt(d, TIMED_OUT + int64_t(d.settleMs * MS)), 0);
    }

    void cancelIsContinuous() {
        SData d = held(0.2);
        settleAndLook(d, ePhase::CLOSING, closeMs(d.z), RELEASE_AT);
        expectNear("cancel fades the hold from 1", fadeAt(d, zoomAt(d, RELEASE_AT)), 1);
    }

    void holdLetsGoAtTheGridAndOnTheScreen() {
        const SGrid GRID = grid(6, SCREEN_W, SCREEN_H, SCREEN_W / SCREEN_H);
        const SRect SLOT = GRID.rects[4];
        const SVec  FROM{700, 400};
        const SVec  AT{820, 310};
        for (double grip : {0.0, 1.0}) {
            const SVec HOLD = holdOffset(1, 1, FROM, AT, SLOT, SCREEN_W, SCREEN_H, grip);
            expectNear("no hold at zoom 1, grip " + std::to_string(grip), HOLD.length(), 0);
        }

        SData d = held(0.3);
        d.from  = FROM;
        d.at    = AT;
        settle(d, ePhase::CLOSING, closeMs(d.z), RELEASE_AT);
        const int64_t LANDED = RELEASE_AT + int64_t(d.settleMs * MS);
        const double  Z      = zoomAt(d, LANDED);
        const double  GRIP   = gripAt(d, LANDED);
        const SVec    HOLD   = holdOffset(Z, fadeAt(d, Z), d.from, d.at, SLOT, SCREEN_W, SCREEN_H, GRIP);
        const SRect   CARD   = placed(SLOT, camera(SLOT, SCREEN_W, SCREEN_H, Z, GRIP), HOLD);
        expect("a cancel lands on the screen exactly", near(CARD.x, 0) && near(CARD.y, 0) && near(CARD.w, SCREEN_W) && near(CARD.h, SCREEN_H),
               std::to_string(CARD.x) + "," + std::to_string(CARD.y) + " " + std::to_string(CARD.w) + "x" + std::to_string(CARD.h));

        const SData START = held(0);
        const SVec  STILL = holdOffset(0, 1, START.from, START.from, SLOT, SCREEN_W, SCREEN_H, 1);
        expectNear("fingers down and still: no hold", STILL.length(), 0);
    }

    void sharedStateRoundTrips() {
        SShared shared;
        SData   sent = held(0.42);
        sent.serial  = 9;
        std::strncpy(sent.monitor, "eDP-1", sizeof(sent.monitor) - 1);
        publish(shared, sent);
        SData got;
        expect("a published state reads back", read(shared, got) && std::memcmp(&got, &sent, sizeof(SData)) == 0);
        expect("a write leaves the sequence even", shared.seq.load() == 2);

        shared.seq.store(3);
        expect("a write in progress is not read", !read(shared, got));

        shared.seq.store(4);
        SData older  = sent;
        older.version = STATE_VERSION - 1;
        publish(shared, older);
        expect("another version is not read", !read(shared, got));
    }

    void expectSlot(const std::string& name, const std::vector<int>& here, const std::vector<int>& elsewhere, int active, int index, int count) {
        const SSlot SLOT = slotOf(here, elsewhere, active);
        expect(name, SLOT.index == index && SLOT.count == count, "index " + std::to_string(SLOT.index) + " of " + std::to_string(SLOT.count));
    }

    void slotsFollowCoresList() {
        expectSlot("core's model test: 1 2 4 5 7 +", {7, 2}, {3}, 7, 4, 6);
        expectSlot("fresh session: 1-5 +", {1}, {}, 1, 0, 6);
        expectSlot("persistent ones on another monitor drop out", {9}, {1, 2}, 9, 3, 5);
        expectSlot("active not yet in the list is added", {}, {}, 8, 5, 7);
        expectSlot("duplicates count once", {2, 2, 6}, {}, 6, 5, 7);
    }

}

int main() {
    gridMatchesTheShellsOldCardGrid();
    openingThenUnclaimedCloseIsContinuous();
    cancelIsContinuous();
    holdLetsGoAtTheGridAndOnTheScreen();
    sharedStateRoundTrips();
    slotsFollowCoresList();
    std::printf("%d of %d checks passed\n", g_checks - g_failures, g_checks);
    return g_failures == 0 ? 0 : 1;
}
