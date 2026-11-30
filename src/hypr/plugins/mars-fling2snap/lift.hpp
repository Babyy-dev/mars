// mars-fling2snap: the lift, a held window drawn slightly larger about the grab point with a soft shadow under it.
#pragma once
#include "common.hpp"

namespace mars_fling2snap {

    void liftStart();
    void liftBegin(const PHLWINDOW& w, const Vector2D& grabGlobal);
    void liftEnd(const PHLWINDOW& w);
    void liftForget(const PHLWINDOW& w);
    void liftShutdown();

}
