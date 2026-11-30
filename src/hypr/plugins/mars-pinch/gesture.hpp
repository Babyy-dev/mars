// mars-pinch: four- and five-finger pinches taken from Hyprland, where they settle when let go, and the socket2 events.
#pragma once
#include "common.hpp"

namespace mars_pinch {

    void onPinchBegin(const IPointer::SPinchBeginEvent& e, Event::SCallbackInfo& info);
    void onPinchUpdate(const IPointer::SPinchUpdateEvent& e, Event::SCallbackInfo& info);
    void onPinchEnd(const IPointer::SPinchEndEvent& e, Event::SCallbackInfo& info);
    void advance(int64_t now);
    void handOff();
    void dropGesture();
    void initGesture();
    void exitGesture();

}
