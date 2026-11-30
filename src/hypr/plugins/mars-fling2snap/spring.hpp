// mars-fling2snap: the glide, a window's on-screen position travelling to its rest on a spring, catching or releasing it, and a parked window's position following its size.
#pragma once
#include "common.hpp"

namespace mars_fling2snap {

    std::optional<Vector2D> glide(const PHLWINDOW& w, const Vector2D& rest, const Vector2D& velocity);
    std::optional<Vector2D> followSize(const PHLWINDOW& w, const Vector2D& from, const Vector2D& rest);
    void                    catchGlide(const PHLWINDOW& w);
    void                    forgetGlide(const PHLWINDOW& w);
    void                    releaseGlides();

}
