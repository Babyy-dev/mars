// Telling a shake from ordinary pointer motion: motion is cut into strokes where it turns back, and a run of quick strokes is a shake.
#include "detect.hpp"

namespace mars_shake {

    constexpr double PAUSE_MS       = 120;
    constexpr double TURN_BACK      = 0.5;
    constexpr double MIN_STROKE_PX  = 40;
    constexpr double MAX_STROKE_MS  = 260;
    constexpr double MIN_SPEED      = 700;
    constexpr double MIN_STRAIGHT   = 0.6;
    constexpr double RUN_MS         = 900;
    constexpr size_t STROKES_TO_ARM = 4;
    constexpr double SPEED_OF_ONE   = 2000;
    constexpr double SWAY_STROKE_PX = 20;
    constexpr double SWAY_STROKE_MS = 450;
    constexpr double SWAY_SPEED     = 250;

    double dot(const Vector2D& a, const Vector2D& b) {
        return a.x * b.x + a.y * b.y;
    }

    void CShakeDetector::reset() {
        m_last.reset();
        m_stroke = {};
        m_quick.clear();
    }

    void CShakeDetector::setEngaged(bool engaged) {
        m_engaged = engaged;
    }

    SVerdict CShakeDetector::feed(const Vector2D& pos, Clock::time_point at) {
        if (!m_last || msBetween(m_lastAt, at) > PAUSE_MS) {
            reset();
            m_last   = pos;
            m_lastAt = at;
            m_stroke = {.travel = {}, .length = 0, .start = at, .end = at};
            return {};
        }

        const Vector2D STEP     = pos - *m_last;
        const auto     PREVIOUS = m_lastAt;
        m_last                  = pos;
        m_lastAt                = at;

        const double LENGTH = STEP.size();
        if (LENGTH <= 0)
            return {};

        const bool TURNED = m_stroke.length >= MIN_STROKE_PX && dot(STEP, m_stroke.travel) < -TURN_BACK * LENGTH * m_stroke.travel.size();
        if (!TURNED) {
            m_stroke.travel = m_stroke.travel + STEP;
            m_stroke.length += LENGTH;
            m_stroke.end = at;
            return {};
        }

        const auto VERDICT = closeStroke();
        m_stroke           = {.travel = STEP, .length = LENGTH, .start = PREVIOUS, .end = at};
        return VERDICT;
    }

    SVerdict CShakeDetector::closeStroke() {
        const double MS       = std::max(msBetween(m_stroke.start, m_stroke.end), 1.0);
        const double SPEED    = m_stroke.length / MS * 1000.0;
        const double STRAIGHT = m_stroke.travel.size() / m_stroke.length;

        if (MS > MAX_STROKE_MS || SPEED < MIN_SPEED || STRAIGHT < MIN_STRAIGHT) {
            m_quick.clear();
            const bool SWAYED = m_engaged && MS <= SWAY_STROKE_MS && SPEED >= SWAY_SPEED && m_stroke.travel.size() >= SWAY_STROKE_PX;
            return {.kind = SWAYED ? eVerdict::SWAY : eVerdict::NONE};
        }

        m_quick.push_back({.end = m_stroke.end, .speed = SPEED});
        while (!m_quick.empty() && msBetween(m_quick.front().end, m_stroke.end) > RUN_MS)
            m_quick.pop_front();

        if (m_engaged || m_quick.size() >= STROKES_TO_ARM)
            return {.kind = eVerdict::SHAKE, .strength = SPEED / SPEED_OF_ONE};
        if (m_quick.size() == STROKES_TO_ARM - 1)
            return {.kind = eVerdict::WARMING};
        return {};
    }

}
