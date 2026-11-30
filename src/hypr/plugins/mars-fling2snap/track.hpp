// mars-fling2snap: pointer samples while a window is held, and how fast it was going when let go.
#pragma once
#include "common.hpp"

namespace mars_fling2snap {

    void     trackBegin(const Vector2D& pos);
    Vector2D trackEnd(Clock::time_point release);
    void     trackStop();

}
