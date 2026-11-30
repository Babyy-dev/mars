// mars-fling2snap: the allowed area, outer boxes, and parked windows kept against their edge while the screen around them changes.
#pragma once
#include "common.hpp"

namespace mars_fling2snap {

    bool     throwable(const PHLWINDOW& w);
    SRect    allowedArea(const PHLWINDOW& w);
    SRect    outerBox(const PHLWINDOW& w);
    Vector2D toLogical(const PHLWINDOW& w, const SVec& outerPos);

    void     park(const PHLWINDOW& w, const SParkSpot& spot);
    bool     anyParked();
    void     scheduleRepark();
    void     followWorkspace(const PHLWORKSPACE& ws, const PHLMONITOR& mon);
    void     unpark(const PHLWINDOW& w);
    void     forgetParked();

}
