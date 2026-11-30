// mars_hypr: how fast a held thing was moving when it was let go, from the hand's last few positions. Plain maths, shared with the shell.
#pragma once

#include "throw.hpp"

#include <algorithm>
#include <deque>
#include <iterator>

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    class CReleaseSpeed {
      public:
        static constexpr double WINDOW_SECONDS   = 0.070;
        static constexpr double MIN_SPAN_SECONDS = 0.004;
        static constexpr double KEEP_SECONDS     = 0.200;
        static constexpr double MAX_SPEED        = 8000;

        void add(const SVec& pos, double atSeconds) {
            m_samples.push_back({.atSeconds = atSeconds, .pos = pos});
            while (m_samples.size() > 2 && atSeconds - m_samples.front().atSeconds > KEEP_SECONDS)
                m_samples.pop_front();
        }

        SVec at(double releaseSeconds) const {
            const auto FIRST = std::ranges::find_if(m_samples, [releaseSeconds](const SSample& s) { return releaseSeconds - s.atSeconds <= WINDOW_SECONDS; });
            if (std::distance(FIRST, m_samples.end()) < 2)
                return {};

            const double SPAN = releaseSeconds - FIRST->atSeconds;
            if (SPAN <= MIN_SPAN_SECONDS)
                return {};

            const SVec   VELOCITY = (m_samples.back().pos - FIRST->pos) * (1 / SPAN);
            const double SPEED    = VELOCITY.length();
            return SPEED > MAX_SPEED ? VELOCITY * (MAX_SPEED / SPEED) : VELOCITY;
        }

        void clear() {
            m_samples.clear();
        }

      private:
        struct SSample {
            double atSeconds = 0;
            SVec   pos;
        };

        std::deque<SSample> m_samples;
    };

}

#pragma GCC visibility pop
