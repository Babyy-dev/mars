// The three hooks on CWorkspaceSwipeGesture (begin, update, end) and the hook handles they read the originals from.
#pragma once
#include "common.hpp"

namespace mars_swipe {

inline CFunctionHook* g_beginHook  = nullptr;
inline CFunctionHook* g_updateHook = nullptr;
inline CFunctionHook* g_endHook    = nullptr;

void onBegin(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureBegin& e);
void onUpdate(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureUpdate& e);
void onEnd(CWorkspaceSwipeGesture* self, const ITrackpadGesture::STrackpadGestureEnd& e);

}
