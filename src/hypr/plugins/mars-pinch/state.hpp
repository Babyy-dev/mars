// mars-pinch: the shared-memory file the shell reads each frame of a pinch, and the gesture's state written into it.
#pragma once
#include "common.hpp"

namespace mars_pinch {

    inline pinch::SData g_data;

    void openState();
    void closeState();
    void publish();

}
