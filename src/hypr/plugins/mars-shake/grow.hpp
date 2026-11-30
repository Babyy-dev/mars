// The size of the cursor over time: a spring that grows it while the pointer shakes and brings it back when the shaking stops.
#pragma once
#include "common.hpp"

namespace mars_shake {

    void onShake(double strength);
    void onWarming();
    void onSway();
    void onClick();
    bool growing();
    bool drawsOn(const PHLMONITOR& mon);
    double cursorScale();
    void stopNow();
    void initGrow();
    void exitGrow();

}
