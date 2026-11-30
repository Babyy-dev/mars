// mars-pinch: the monitor's overview cards (its workspaces in the shell's order) and whether the overview layer is on it.
#pragma once
#include "common.hpp"

namespace mars_pinch {

    SRect activeSlot(const PHLMONITOR& mon);
    bool  overviewShown(const PHLMONITOR& mon);

}
