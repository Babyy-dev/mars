"""Springs, and the named feels every panel moves with. No GTK, so a process that never
loads it (the media bar feed's lock screen) moves the same way as the panels.
motion.py has the rules and Presence."""

import math


class Spring:
    """A value pulled toward `target`: unit mass, stiffness k, damping c."""

    def __init__(self, k: float, c: float, value: float = 0.0):
        self.k, self.c = k, c
        self.value = self.target = value
        self.speed = 0.0

    @classmethod
    def feel(cls, feel: tuple[float, float], value: float = 0.0) -> "Spring":
        return cls(*stiffness(*feel), value=value)

    def set_feel(self, feel: tuple[float, float]) -> None:
        self.k, self.c = stiffness(*feel)

    def jump(self, value: float) -> None:
        self.value = self.target = value
        self.speed = 0.0

    def step(self, dt: float) -> bool:
        """Advance dt seconds; False once it has settled on its target."""
        n = max(1, int(dt / 0.004))  # small steps keep a stiff spring stable
        h = dt / n
        for _ in range(n):
            self.speed += (self.k * (self.target - self.value) - self.c * self.speed) * h
            self.value += self.speed * h
        if abs(self.target - self.value) < 1e-3 and abs(self.speed) < 1e-2:
            self.value, self.speed = self.target, 0.0
            return False
        return True


def stiffness(response: float, damping: float) -> tuple[float, float]:
    """A spring described by response and damping -> (k, c). response: seconds for one undamped
    swing; damping: 1 settles without overshoot, lower overshoots more."""
    w = 2 * math.pi / response
    return w * w, 2 * damping * w


# Feels, as (response s, damping). Pick by what the motion means, not by taste per panel.
ENTER = (0.32, 0.60)   # a panel arriving: quick, a visible overshoot (~9% of its way) and back
LEAVE = (0.20, 1.0)    # a panel going: quick, no overshoot
FADE = (0.16, 1.0)     # opacity: quicker than the scale it goes with
LEAVE_LIMIT_MS = 450   # leave() finishes by then even with no frames coming (output off,
                       # screen locked: the compositor stops asking hidden surfaces to draw)
GLIDE = (0.30, 1.0)    # a value moving (a bar, a number): no overshoot
DRIFT = (1.6, 1.0)     # something floating away (a reaction rising over a call): slow, easing out
UNFOLD = (0.24, 0.60)  # a menu opening out of where it was asked for: quick, past it a little and back
ARRIVE = (0.32, 0.65)  # a message coming into a list, the room opening for it: a little bounce
FIT = (0.26, 0.75)     # a card taking its content's new size (a page pushed, a list grown, a row opened)
SNAP = (0.25, 0.55)    # a toggle's mark (a slash, a shackle): fast, ~15% overshoot
POP = (0.24, 0.30)     # an icon reacting to a toggle: springy
WOBBLE = (0.21, 0.20)  # a little head-shake: a few quick, dying swings
PRESS = (0.15, 1.0)    # a control sinking under the finger and back up (motion.press)
STRETCH = (0.275, 0.37)  # a rubber band let go (the OSD pulled past its end): bouncy back
TRACK = (0.168, 1.0)   # a level following a finger: closely, still not a jump
MELT = (0.5, 0.95)     # one digit melting into the next on the lock's clock
COVER = (0.38, 1.0)    # the lock drawn over the desktop or taken off it: a whole-screen flight, no overshoot
PAGE = (0.28, 1.0)     # a page let go of (or stepped to): on with the finger's speed, no overshoot
LEAD = (0.22, 1.0)     # the front edge of a pill sliding to a new place (the bar's workspace)...
TRAIL = (0.38, 1.0)    # ...and its back edge, behind it: it stretches as it goes, then gathers
REVEAL = (0.30, 0.55)  # a chosen region's box growing from where it was to where it is: quick, a visible overshoot and back


class Envelope:
    """A level that follows a jumpy input (a microphone's): it rises toward a louder input
    in about `attack` s and sinks toward a quieter one in about `release` s (one-pole, per
    step), so speech reads as lively and silence settles gently instead of dropping."""

    def __init__(self, attack: float, release: float, value: float = 0.0):
        self.attack, self.release = attack, release
        self.value = self.target = value

    @classmethod
    def feel(cls, feel: tuple[float, float], value: float = 0.0) -> "Envelope":
        return cls(*feel, value=value)

    def jump(self, value: float) -> None:
        self.value = self.target = value

    def step(self, dt: float) -> bool:
        tau = self.attack if self.target > self.value else self.release
        self.value += (self.target - self.value) * (1 - math.exp(-dt / tau))
        if abs(self.target - self.value) < 1e-3:
            self.value = self.target
            return False
        return True


# Envelope feels, as (attack s, release s)
VOICE = (0.025, 0.22)  # a voice's loudness: up with each syllable, down between words
AURA = (0.08, 0.45)    # a glow that swells with a voice: slower both ways, no flicker
SYLLABLE = (0.02, 0.07)  # a voice drawn as it goes by: each syllable its own peak
WASH = (0.1, 0.0714285714)  # a colour wash over a frozen screen (the lens)
SHADE = (0.0625, 0.0625)  # a shade or highlight settling over what was chosen there
SHIFT = (0.0833333333, 0.0833333333)  # the frozen screen sliding out of a sheet's way
INK = (0.0555555556, 0.0555555556)  # a drawn stroke fading once the finger lets go
