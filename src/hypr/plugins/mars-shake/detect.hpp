// Telling a shake from ordinary pointer motion: motion is cut into strokes where it turns back, and a run of quick strokes is a shake.
#pragma once
#include "common.hpp"

namespace mars_shake {

    enum class eVerdict {
        NONE,
        WARMING,
        SHAKE,
        SWAY,
    };

    struct SVerdict {
        eVerdict kind     = eVerdict::NONE;
        double   strength = 0;
    };

    class CShakeDetector {
      public:
        SVerdict feed(const Vector2D& pos, Clock::time_point at);
        void     reset();
        void     setEngaged(bool engaged);

      private:
        struct SStroke {
            Vector2D          travel;
            double            length = 0;
            Clock::time_point start;
            Clock::time_point end;
        };

        struct SQuickStroke {
            Clock::time_point end;
            double            speed = 0;
        };

        SVerdict                 closeStroke();

        std::optional<Vector2D>  m_last;
        Clock::time_point        m_lastAt;
        SStroke                  m_stroke;
        std::deque<SQuickStroke> m_quick;
        bool                     m_engaged = false;
    };

}
