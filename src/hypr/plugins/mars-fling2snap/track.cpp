// mars-fling2snap: pointer samples while a window is held, and how fast it was going when let go.
#include "track.hpp"
#include "mars_hypr/release_speed.hpp"

namespace mars_fling2snap {

    namespace {

        mars_hypr::CReleaseSpeed g_speed;
        CHyprSignalListener      g_motionListener;

        double secondsAt(Clock::time_point at) {
            return std::chrono::duration<double>(at.time_since_epoch()).count();
        }

        void addSample(const Vector2D& pos, Clock::time_point at) {
            g_speed.add({pos.x, pos.y}, secondsAt(at));
        }

    }

    void trackBegin(const Vector2D& pos) {
        g_speed.clear();
        addSample(pos, Clock::now());
        g_motionListener = Event::bus()->m_events.input.mouse.move.listen([](Vector2D, Event::SCallbackInfo&) {
            if (!g_broken)
                guarded("pointer motion", [] { addSample(g_pInputManager->getMouseCoordsInternal(), Clock::now()); });
        });
    }

    Vector2D trackEnd(Clock::time_point release) {
        const SVec VELOCITY = g_motionListener ? g_speed.at(secondsAt(release)) : SVec{};
        trackStop();
        return {VELOCITY.x, VELOCITY.y};
    }

    void trackStop() {
        g_motionListener.reset();
        g_speed.clear();
    }

}
