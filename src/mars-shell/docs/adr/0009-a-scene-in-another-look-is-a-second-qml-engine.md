# A scene in another look is drawn by a second QML engine

Settings > Theme compares the saved look with the tried one on a slider. The "Saved" side has
to be live: a picture grabbed when the trial started kept the framing and panels of that moment,
so a View or Panel picked during the trial showed on one side only.

Every colour comes from the `Theme` singleton, read in about 700 places. Qt creates a C++
singleton once per QML engine, so `SavedLook` builds the saved side's scene in an engine of its
own, whose `Theme` reads core's `theme.saved`, and places the scene's items in the Settings
window. No QML file reads its colours differently. The engine exists only while a choice is
tried and the preview is on screen. Anything shared between engines through a C++ singleton must not hold one engine's
script values: `Core` and `Launch` are per engine for that reason.

Rejected: `Theme` as an attached property passed down the item tree, which every reader of a
colour would pay for in every window, for one preview; and recolouring a copy of the live scene
in a shader, which can't map blends, glass and the wallpaper back to another palette.
