# Shared plugin code: context for agents

Code more than one Hyprland plugin here uses. It has no Makefile, so `mars-hypr-plugins` never
builds it on its own: each plugin compiles the headers into its own `.so`.

## The visibility rule

Every plugin is built with default symbol visibility (`mars-press/Makefile` says why:
`-fvisibility=hidden` gives a plugin null copies of Hyprland's inline globals). All plugins share
Hyprland's process, so an inline function compiled into two plugins under the same name is
resolved by the dynamic linker to one plugin's copy, and unloading that plugin would leave the
other calling unmapped code. So every header here:

1. includes the Hyprland and std headers it needs first,
2. then `#pragma GCC visibility push(hidden)`, `namespace mars_hypr { ... }`, `#pragma GCC visibility pop`,
3. is header-only (inline functions and templates; no `.cpp`), and declares nothing of Hyprland's
   inside the pragma.

## The shell uses the std-only headers

`spring_shape.hpp`, `throw.hpp` and `release_speed.hpp` include nothing of Hyprland's, and the
shell's `Throw` (`src/mars-shell/ui/src/motion`) compiles them in, so a thrown Now Playing card
and a thrown window land and move by one rule. Keep them free of Hyprland and hyprutils headers.

## Using it

A plugin's Makefile adds `-I../shared` to `CXXFLAGS` and
`SHARED := $(wildcard ../shared/mars_hypr/*.hpp)` to the `.so`'s prerequisites, and its code
includes `"mars_hypr/<file>.hpp"` (the folder keeps them apart from a plugin's own `hooks.hpp` or
`spring.hpp`). Everything takes the plugin's `HANDLE` and its name (`"mars-swipe"`), which starts
every error message.

| File | Gives |
|---|---|
| `mars_hypr/version.hpp` | `requireSameHyprland(plugin)`: throws when built for another Hyprland |
| `mars_hypr/hooks.hpp` | `findExact` (one function whose name, demangled from its symbol, starts with `wanted`, so never a "virtual thunk to" it; throws when none or several), `createHook`, `hookOrThrow` (create and install, removed again on failure), `hookAll` (install a set; on failure remove all, false) |
| `mars_hypr/guard.hpp` | `guarded(where, fn, onError)`, and `turnOffAfterError(handle, plugin, broken, where, what, stop)`: the plugin's `disableAfterError` passes its own flag and stop |
| `mars_hypr/reach.hpp` | `SPrivate<Name, Member>` + `SReach<Private, &Class::m_member>`: a private member through `reach(Private{})` |
| `mars_hypr/spring_shape.hpp` | `SSpring` from `springOf(response, damping)`, `overshoot`, `capSpeed`; std only |
| `mars_hypr/spring_curve.hpp` | `springCurve(spring, span)` (hyprutils `SSpringCurve`, also for stepping a value per frame with `advanceSpring`); no private access, so any `.cpp` may include it |
| `mars_hypr/spring.hpp` | everything in `spring_curve.hpp`, plus `registerSpring(name, spring, span)`, `springConfig(values, curve)`, `startSpring(var, from, goal, config, velocity)` |
| `mars_hypr/throw.hpp` | `SVec`, `SRect`, `aim(thrown, velocity, area, params)` (drop, glide or park), `restFor(spot, size, area)`, `SAimParams` defaults, `THROW_OVERSHOOT_PX`; std only |
| `mars_hypr/release_speed.hpp` | `CReleaseSpeed`: pointer samples in, velocity at release out; std only |
| `test/throw_test.cpp` | `make -C ../mars-fling2snap test`: every branch of `aim()` and `restFor()`, and release speeds |
| `feels.py` | `python3 -I ../shared/feels.py FEELS_JSON NAME...` prints a header of the shell's feels (`src/mars-shell/ui/feels.json`): `SFeel FEEL_<NAME>` for a spring, `double <NAME>` for a number; include it where `SFeel {response, damping}` is declared |
| `rig/` | a private headless Hyprland that loads the plugins named on its command line, test clients (foot) and a scripted virtual pointer (`rig/README.md`) |

## Facts the code can't show

- `findExact` demangles each match's `signature` itself and never reads Hyprland's `demangled`:
  `findFunctionsByName` (0.57) skips its line count when a matching symbol fails `dlsym`
  (`__cxa_begin_catch@CXXABI_1.3` for `"begin"`), so every later match carries the previous
  symbol's demangled name. mars-swipe's `CWorkspaceSwipeGesture::begin(` was "not found" that way,
  and a hook could have landed on a neighbouring overload.

- `SReach`'s explicit instantiation must sit at global scope or in `mars_hypr`: GCC refuses an
  explicit instantiation in a namespace that does not enclose the template's. Each one goes in one
  `.cpp`; `spring.hpp` holds one for `m_fSpringVelocity`, so a plugin includes it from one `.cpp`
  (other files take the shape from `spring_shape.hpp`).
- A plugin class with a `mars_hypr` type as a field gets GCC's "declared with greater visibility
  than the type of its field" warning: keep such values in functions, or copy the numbers out.
- `startSpring` sets the velocity after assigning the goal: assigning it restarts the spring and
  clears the velocity.
- `capSpeed` returns the speed unchanged under 0.5 px to go; mars-swipe and mars-fling2snap both
  treat that as no glide.
