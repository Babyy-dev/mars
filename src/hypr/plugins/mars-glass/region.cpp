// mars-glass: a surface's background-effect blur region split back into the rounded cards it was built from.
#include "region.hpp"

#include <hyprland/src/config/ConfigValue.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>

#include <cstring>
#include <limits>
#include <numeric>

namespace mars_glass {

    namespace {

        // the shell eases its corner power to a circle as the radius nears half the shorter side, from this much of it
        constexpr double CIRCLE_FROM = 0.75;
        constexpr float  RADIUS_STEP = 0.25F;
        constexpr size_t CACHE_SIZE  = 16;

        struct SEntry {
            const void*                 owner = nullptr;
            float                       power = 0.F;
            std::vector<pixman_box32_t> rects;
            std::vector<SCard>          cards;
            uint64_t                    used = 0;
        };
        std::vector<SEntry> g_cache;
        uint64_t            g_tick = 0;

        double smoothstep(double from, double to, double x) {
            const double t = std::clamp((x - from) / (to - from), 0.0, 1.0);
            return t * t * (3 - 2 * t);
        }

        // the shell's corners::power, its CORNER_POWER being what mars-theme gives Hyprland as rounding_power
        double shellPower(double radius, double halfShorter, double base) {
            return std::lerp(base, 2.0, smoothstep(CIRCLE_FROM, 1.0, radius / std::max(halfShorter, 1e-4)));
        }

        double rowInset(double radius, double power, double fromCentre) {
            return radius - std::pow(std::max(0.0, std::pow(radius, power) - std::pow(std::abs(fromCentre), power)), 1 / power);
        }

        int find(std::vector<int>& parent, int i) {
            while (parent[i] != i)
                i = parent[i] = parent[parent[i]];
            return i;
        }

        bool touches(const pixman_box32_t& a, const pixman_box32_t& b) {
            const bool OVERLAP_X = a.x1 < b.x2 && b.x1 < a.x2;
            const bool SAME_BAND = a.y1 == b.y1 && (a.x2 == b.x1 || b.x2 == a.x1);
            return (a.y2 == b.y1 && OVERLAP_X) || SAME_BAND;
        }

        // the radius whose rounded row insets best match the card's top rows: the rows the shell sends
        // are rounded to whole px, so a squircle's flatter rows read as body; ties take the middle
        void fitCorner(SCard& card, const std::vector<int>& inset, double base) {
            const int HALF = sc<int>(inset.size());
            int       k    = 0;
            while (k < HALF && inset[k] > 0)
                ++k;
            const double HALF_SHORTER = std::min(card.box.w, card.box.h) / 2.0;
            if (k == 0 || HALF_SHORTER < 1) {
                card.radius = 0.F;
                card.power  = 2.F;
                return;
            }

            const double LOW    = std::max<double>(RADIUS_STEP, k - 1 + RADIUS_STEP);
            const double HIGH   = std::max(LOW, std::min(HALF_SHORTER, 4.0 * k + 4));
            const int    ROWS   = std::min(HALF, sc<int>(std::ceil(HIGH)) + 1);
            double       best   = std::numeric_limits<double>::max();
            double       bestLo = LOW, bestHi = LOW;
            for (double r = LOW; r <= HIGH + 1e-6; r += RADIUS_STEP) {
                const double N       = shellPower(r, HALF_SHORTER, base);
                const int    CORNERS = sc<int>(std::ceil(r));
                double       err     = 0;
                for (int j = 0; j < ROWS; ++j) {
                    const double PREDICTED = j < CORNERS ? std::lround(rowInset(r, N, r - (j + 0.5))) : 0;
                    const double DIFF      = PREDICTED - inset[j];
                    err += DIFF * DIFF;
                }
                if (err < best) {
                    best   = err;
                    bestLo = bestHi = r;
                } else if (err == best && r - bestHi <= RADIUS_STEP + 1e-6)
                    bestHi = r;
            }
            const double R = (bestLo + bestHi) / 2;
            card.radius    = sc<float>(R);
            card.power     = sc<float>(shellPower(R, HALF_SHORTER, base));
        }

        std::vector<SCard> split(const pixman_box32_t* rects, int count, double base) {
            std::vector<int> parent(count);
            std::iota(parent.begin(), parent.end(), 0);
            // pixman keeps rects sorted by band, so only the next band can touch
            for (int i = 0; i < count; ++i)
                for (int j = i + 1; j < count && rects[j].y1 <= rects[i].y2; ++j)
                    if (touches(rects[i], rects[j]))
                        parent[find(parent, j)] = find(parent, i);

            std::vector<SCard> cards;
            std::vector<int>   cardOf(count, -1);
            for (int i = 0; i < count; ++i) {
                const int ROOT = find(parent, i);
                if (cardOf[ROOT] < 0) {
                    cardOf[ROOT] = sc<int>(cards.size());
                    cards.push_back({.box = CBox{sc<double>(rects[i].x1), sc<double>(rects[i].y1), sc<double>(rects[i].x2 - rects[i].x1), sc<double>(rects[i].y2 - rects[i].y1)}});
                    continue;
                }
                auto&        box = cards[cardOf[ROOT]].box;
                const double X1 = std::min<double>(box.x, rects[i].x1), Y1 = std::min<double>(box.y, rects[i].y1);
                const double X2 = std::max<double>(box.x + box.w, rects[i].x2), Y2 = std::max<double>(box.y + box.h, rects[i].y2);
                box                = {X1, Y1, X2 - X1, Y2 - Y1};
            }

            for (size_t c = 0; c < cards.size(); ++c) {
                auto&            card = cards[c];
                const int        TOP = sc<int>(card.box.y), LEFT = sc<int>(card.box.x);
                std::vector<int> inset(sc<size_t>(card.box.h) / 2, sc<int>(card.box.w));
                for (int i = 0; i < count; ++i) {
                    if (cardOf[find(parent, i)] != sc<int>(c))
                        continue;
                    const int FROM = std::max(rects[i].y1, TOP), TO = std::min<int>(rects[i].y2, TOP + sc<int>(inset.size()));
                    for (int y = FROM; y < TO; ++y)
                        inset[y - TOP] = std::min(inset[y - TOP], rects[i].x1 - LEFT);
                }
                fitCorner(card, inset, base);
            }
            return cards;
        }

    } // namespace

    const std::vector<SCard>& cardsOf(const void* owner, const CRegion& region) {
        static auto PPOWER = CConfigValue<Config::FLOAT>("decoration:rounding_power");
        const float POWER  = std::max(*PPOWER, 2.F);

        int         count = 0;
        const auto* rects = pixman_region32_rectangles(region.pixman(), &count);

        ++g_tick;
        for (auto& e : g_cache) {
            if (e.owner != owner)
                continue;
            if (e.power == POWER && sc<int>(e.rects.size()) == count && std::memcmp(e.rects.data(), rects, count * sizeof(pixman_box32_t)) == 0) {
                e.used = g_tick;
                return e.cards;
            }
            e = {.owner = owner, .power = POWER, .rects = {rects, rects + count}, .cards = split(rects, count, POWER), .used = g_tick};
            return e.cards;
        }

        if (g_cache.size() >= CACHE_SIZE)
            g_cache.erase(std::ranges::min_element(g_cache, {}, &SEntry::used));
        g_cache.push_back({.owner = owner, .power = POWER, .rects = {rects, rects + count}, .cards = split(rects, count, POWER), .used = g_tick});
        return g_cache.back().cards;
    }

    void forgetCards() {
        g_cache.clear();
        g_tick = 0;
    }

    bool hasOwnCards(const Desktop::View::CWLSurface& surface) {
        return surface.m_hasBackgroundEffect && !surface.m_blurRegion.empty();
    }

} // namespace mars_glass
