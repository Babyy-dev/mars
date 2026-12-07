# mars-shell

The resident desktop shell (bar, panels, launcher, Settings, Files) and the apps built on its
design system, such as the Store and the Viewer.

## Store

**Store**:
The Mars app that finds, installs, updates and removes software from the Arch repos and the
AUR.
_Avoid_: installer, app center, software center, package manager

**App**:
Something a person launches: it has an icon, a name and a window. The Store browses apps.
_Avoid_: program, application (in UI text)

**Package**:
One pacman or AUR package. An app is installed as a package, but most packages (libraries,
fonts, command-line tools) are not apps; search reaches them too.

**System package**:
An installed package that is not an app on the Installed page: not a catalog app's package and
not an explicitly installed AUR or other foreign package. Installed folds its waiting updates
into one line; Update all updates them with the apps.
_Avoid_: library (many are tools or data), dependency (some were installed on purpose)

**Variant**:
One of several packages of the same app (`localsend`, `localsend-bin`, `localsend-git`). A
package is a variant of an app when its name minus the suffix is the app's name and it
provides that name. The page lists the others as "Other versions".
_Avoid_: flavour, alternative, fork

**Catalog**:
The one file, built daily from the Arch AppStream catalog, Flathub's content, the AUR and the
curated file, that gives the Store its pictures and text. It describes apps; it never decides
what gets installed.
_Avoid_: index, database, feed

**Curated file**:
The hand-edited file in this repo that the daily catalog build reads: the decisions no rule
can make.
_Avoid_: allowlist (when meaning the whole file), config

**Update all**:
The Store's only way to update: every repo package together (`pacman -Syu`), then AUR
packages. Arch can't update one app safely on its own.
_Avoid_: upgrade, per-app update

**Plan**:
What an install or Update all will do, worked out before the password prompt: packages,
download size, free space, whether a restart is needed.
_Avoid_: preview, summary, dry run

**Installed**:
The Store page listing installed apps, with Update all.
_Avoid_: Library, My apps, Updates

**Today**:
The Store's front page, filled anew each day: App of the Day, Apps of the Week, list cards and
Recently updated.
_Avoid_: Home, Discover, Featured

**Category**:
One of the Store's eight sidebar groups (Graphics & Photography, Audio & Video, Games, Office,
Internet & Chat, Developer Tools, Education & Science, Utilities), each a fixed set of
freedesktop main categories. An app belongs to every category its metadata names.
_Avoid_: section, genre, Browse

**Subcategory**:
A finer freedesktop category inside a category (Photography, Raster graphics, Web browser),
shown as a chip on the category page and named in sentence case.
_Avoid_: tag, filter

**Lockup**:
An app's icon, name and summary drawn together; the one way a row or a card names an app.
_Avoid_: tile, badge

**List card**:
A Today card with a title over a few app rows (each with its small button).
_Avoid_: shelf, collection

**Popularity**:
The share of Arch computers that report having a package (pkgstats). It only orders category
pages and breaks ties in search; the Store never shows it.
_Avoid_: downloads, installs, rank

## Calculator

**Calculator**:
The Mars app for arithmetic, scientific functions, units, matrices and equations, on the
libqalculate engine.

**Keypad**:
The set of keys the Calculator shows: the Simple keypad or the Scientific keypad. One switch
flips between them.
_Avoid_: mode, layout

**Stacked**:
The Calculator's arrangement for a tall window: the display on top and one block of keys under
it; second functions sit behind Shift.
_Avoid_: shape, layout, orientation, portrait

**Side by side**:
The Calculator's arrangement for a wide window: function keys on the left, the number pad on
the right.
_Avoid_: shape, layout, orientation, landscape

**Full board**:
The Calculator's arrangement for a large window: every function shown in labelled groups, no
Shift, history in a side column.
_Avoid_: expanded, shape, layout

**Echo line**:
The line above the input that draws the expression as the engine read it, as real math.
_Avoid_: reading, interpretation, preview

**Live result**:
The greyed result shown while typing, before `=`. Empty while the input is incomplete or wrong.

**Blank**:
A ▢ inside an inserted function (∫, Σ, lim) that Tab moves between.
_Avoid_: slot, placeholder

**Second function**:
What a key does with Shift, labelled above the key.
_Avoid_: 2nd, alt

**Variable**:
A name holding a number, a complex number or a matrix, saved across restarts. M, the memory
behind M+ and M−, is one variable.
_Avoid_: memory, named matrix

## Overview

**Pinch**:
Four or five fingers drawn together on the touchpad: the live desktop shrinks into the workspace
overview under the fingers.
_Avoid_: zoom out, pinch gesture

**Spread**:
Fingers drawn apart with the overview open: it zooms into the card under the pointer.
_Avoid_: pinch out, expand

**Hand-off**:
The frame the overview first shows during a pinch: the Hyprland plugin, which drew the start,
stops, and the shell draws the same picture on.
_Avoid_: takeover, switch-over

**Pinch mode**:
The overview while a pinch or spread drives it: its zoom, grip and the fingers' hold come from
the plugin's shared state each frame instead of its own eases.

## Pointer

**Pointer**:
The arrow, hand or other shape that follows the mouse or touchpad on screen. The blinking mark
where typed text goes is not a pointer.
_Avoid_: cursor, mouse cursor

**Pointer theme**:
A named set of pointer shapes drawn by one author, such as Bibata Modern Classic (the default)
or macOS. Settings > Pointer lists the ones Mars offers; the default comes first.
_Avoid_: cursor theme, pointer style, cursor set

**Custom colours**:
A fill and an outline the user picks for a pointer theme whose drawings can be recoloured, in
place of one of the colours its author ships. Shown as the Custom dot under the theme's card.
_Avoid_: own colours, user colours

## Fonts

**Text size**:
The one factor all text is drawn at, in the shell and in apps, picked from five stops on
Settings > Fonts. It grows text and the boxes that hold it, not pictures or spacing.
_Avoid_: zoom (a window's own Ctrl+=), scale (Arrangement > Size), font size

## Wallpaper

**Collection**:
A GitHub repo, or a folder in one, whose pictures Settings offers as wallpapers for a theme.
_Avoid_: catalog (that is the Store's file)

**Made for** (a scheme):
A picture inside one of that scheme's collections. It keeps its own colours when picked, unless
the wallpaper follows a chosen accent; every other picture is recoloured.
_Avoid_: native, matching

**Depth map**:
The stored picture beside a wallpaper that says how near each point of it is: bright is near.
Worked out once per wallpaper by a small model, on the machine.
_Avoid_: depth (alone), heightmap, z-map

**Flat**:
A wallpaper whose depth map Mars doesn't trust, usually flat art the model reads as a bowl
(edges near, middle far). No depth effect uses it. The rule that decides it is the **flat
check**.
_Avoid_: bowl, gated, the gate, 2D

**Depth effects**:
The feature that works out depth maps and lets the wallpaper (and later the lock screen) use
them. On by default; off means nothing runs, and the model is deleted after a day.
_Avoid_: parallax (that is one effect), 3D wallpaper

**Parallax**:
The depth effect on the desktop wallpaper: for a moment after a workspace switch, a three-finger
swipe, an unlock or while the overview zooms, near things in the picture move against far ones,
then it rests as the plain picture.
_Avoid_: tilt, 3D effect

**Still plane**:
The depth that doesn't move in the parallax: the far background. Nearer things move more.
_Avoid_: focus, anchor plane

**Nudge**:
The parallax after a workspace switch: out the way the windows go and back.
_Avoid_: bump, kick

**Step back**:
The parallax while something covers the desktop: near things spread out from the centre, as if
the picture had come toward you. The lock steps it back at once, hidden; the overview's cards
step back as they shrink into the grid and stay back while a picked one grows.
_Avoid_: zoom (that is the overview's camera), figure-eight

**Settle**:
The stepped-back wallpaper coming forward to rest in one glide, when the lock or the overview
goes.
_Avoid_: snap back, return

**Covered**:
The desktop while the overview or the lock screen is over it. A workspace switch made while it
is covered doesn't nudge the wallpaper; it settles when the cover goes.
_Avoid_: hidden, obscured, cue

## VPN

**Auto-Connect**:
The VPN turning itself on when the computer joins Wi-Fi that isn't trusted, and off again on
Wi-Fi that is. It uses its own server (Most Used, Last Used, or one chosen), never changed by
connecting somewhere by hand.
_Avoid_: Connect on Demand, on-demand (the old name)

**Place**:
What the Server list offers: a country, a city, or one server. Connecting to a place picks
its fastest server.
_Avoid_: location (in UI text; `location` is the saved key of the place last chosen by hand)

**Cloudflare WARP**:
Cloudflare's free VPN, offered in the Server list before it is set up. It hides your traffic
from the Wi-Fi you're on, but not your country.
_Avoid_: WARP alone in UI text, free VPN

**Local Network**:
The VPN option that lets private addresses (the home or office network, other subnets behind
its router) skip the VPN. On unless turned off. The VPN's own DNS server stays inside it.
_Avoid_: LAN passthrough, split tunnel (that is choosing per app or per address)

## Shortcuts

**Shortcut**:
A saved list of steps that does a job in one go, run by hand or by an automation. Built in the
Shortcuts feature; kept per machine, never shipped with Mars.
_Avoid_: keyboard shortcut (that is a **Keyboard Shortcut**), routine, flow, macro, workflow

**Keyboard Shortcut**:
A key combination bound to something, listed on the Keyboard Shortcuts page.
_Avoid_: shortcut alone, keybind (in UI text)

## Settings

**In effect**:
What core's topic says is set now: the scheme, prompt, font or pointer look the system uses. A
tried one is in effect until it is saved or put back.
_Avoid_: current, settled (that is a slider let go)

**Saved look**:
The scheme, accent and wallpaper settings.toml holds while another choice is tried: the "Saved"
side of the Theme preview, drawn live beside the one in effect.
_Avoid_: before, old theme, original (that is a wallpaper's kept picture)

**Held pick**:
What the user just picked, shown as chosen (with a spinner) from the click until it is in effect,
the call fails, or core publishes a different value after the call succeeds. A newer pick takes
its place.
_Avoid_: pending, asked, waiting

**Settings index**:
Every page and every row or header title of Settings, with the words people type for each
(`ui/qml/settings/index.json`). Settings' search and the launcher find settings through it.
_Avoid_: search index (the Files index is another), registry, catalog

**Row link**:
A page plus a row's title as shown (`settings.open {page, row}`): Settings opens the page,
scrolls the row into view and flashes it once.
_Avoid_: deep link, anchor, URL

**Open at login**:
An app the session starts when the user logs in: an XDG autostart entry
(`~/.config/autostart`, `/etc/xdg/autostart`) the session would start, listed on Settings >
Apps. Mars's own daemons are not; they are switched in Activity.
_Avoid_: startup apps, autostart, login items (search words only)

## Bar

**Bar item**:
One thing on the bar: the Mars logo, the workspace strip, or a status item such as the
calendar, Wi-Fi or the battery.
_Avoid_: module (that is a part of core), widget, applet, icon (some items show text)

**Mars logo**:
The bar item that opens notifications. It sits at the far left or the far right of the bar,
as the user picks.
_Avoid_: notifications button, start button, menu button

**Workspace strip**:
The bar item that shows the workspaces. It sits in the left, middle or right bar place, as the
user picks, always as an item group of its own.
_Avoid_: workspaces bar, workspace switcher, pager

**Bar place**:
The left, the middle or the right of the bar: the left starts at the bar's left edge, the right
ends at its right edge, the middle is centred. Each holds item groups in reading order, or none.
_Avoid_: place alone (that is the VPN's), side, section, zone; arrangement for where the bar's
items sit (Arrangement is the screens' page in Settings)

**Item group**:
Bar items drawn side by side as one run. On the islands background each group is one glass pill.
_Avoid_: island (that is the pill drawn under a group), cluster, section

**Item run**:
The bar items before the workspace strip (the start run) or after it (the end run), in the
order the user dragged them into. With the strip in the middle the two runs sit on either side of
it; with the strip at a side they join into one item group, the start run first. The Mars logo
and the strip are in no run.
_Avoid_: section, side (a run is not a bar place)

**Bar background**:
What the bar's items are drawn on: opaque (the theme's background colour), glass (that colour,
see-through, over the blurred desktop) or islands (a glass pill under each item group, the
wallpaper itself between them).
_Avoid_: bar colour, material, transparency, translucent

**Workspace numbers**:
Where the bar's workspace numbers start: at 0 (the first workspace is workspace 0, Super+0
goes there) or at 1 (Super+1 goes to the first, Super+0 to the tenth). The keys always match the
labels.
_Avoid_: numbering offset, index, zero-based

**Workspace 0**:
The first workspace while numbers start at 0. The bar shows it as the icon the user picked
(the book unless changed; the digit 0 is one of the choices).
_Avoid_: home workspace (the default icon is a book, not a house), zeroth workspace

## Power

**Sleep culprit**:
The one device, driver or process the kernel names as the reason a sleep failed or a wake was
slow. Mars shows it; it never guesses one from the hardware.
_Avoid_: blocker, offender, blame

**Sleep lock**:
An app's request to the system not to sleep, held until the app lets go (systemd's block
inhibitor on sleep). Mars names who holds one when it stops a sleep.
_Avoid_: wake lock, inhibitor (in UI text)

## Firewall

**Firewall**:
ufw, denying what comes in and allowing what goes out; Settings > Firewall turns it on and off.
_Avoid_: ufw (in UI text)

**Allowance**:
What the firewall lets in, by name: an app profile (Mars Link, Hotspot, LocalSend), a rule's
comment, or its port. Mars keeps its own; any other is the person's rule, shown and not changed.
_Avoid_: exception, hole, open port

**Block all**:
"Block all incoming connections": one rule above every allowance that shuts them all out
without removing them; turning it off brings them back as they were.
_Avoid_: shields up, lockdown

## Fingerprint

**Fingerprint**:
A saved print with the name given to it; until named it is "Fingerprint N", N its slot's place.
_Avoid_: print, template

**Reader**:
The fingerprint device fprintd talks to.
_Avoid_: sensor, scanner

**Slot**:
One of fprintd's ten storage places for a person's prints. Never shown, and never the finger
that was used: names say that.
_Avoid_: finger name

**Adding a fingerprint**:
Touching the reader until fprintd has the whole print. `enrol` stays the code's word.
_Avoid_: enrol, register (in UI text)

**Touch**:
One press or swipe on the reader.
_Avoid_: scan, stage

**Administrator prompt**:
The sheet that asks before something changes the system (polkit's).
_Avoid_: polkit (in UI text)

**Fingerprint step**:
The part of an administrator prompt that waits for a touch (`touching`).

**Touch offer**:
The root side's one-time permission for the next administrator prompt conversation to have a
fingerprint step (`offer-touch`, a flag the gate takes within 10 s). Without one the prompt
asks the password.
_Avoid_: password chosen (the old skip flag, turned around)
