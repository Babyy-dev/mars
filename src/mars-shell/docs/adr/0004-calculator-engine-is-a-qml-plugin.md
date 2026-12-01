# The Calculator's engine is a QML plugin that only the Calculator loads

The Calculator links libqalculate, which has only a C++ API, through a small QML plugin library
that the Calculator's QML imports. mars-ui itself never links it.

mars-ui is one executable for the bar, lock screen and every app. libqalculate changes its
soname on Arch updates (`libqalculate.so.23`), and a binary linked to the old one fails to
start until rebuilt; linked into mars-ui, a calculator library update would stop the lock
screen. As a plugin, only the Calculator fails, and a pacman hook rebuilds it.

Spawning `qalc` per key (as the launcher does) loses the engine's state (`ans`, variables,
angle unit) and the parsed expression the echo line draws. A Rust process over a `cxx` bridge
has the same rebuild need plus a socket between keys and answers.
