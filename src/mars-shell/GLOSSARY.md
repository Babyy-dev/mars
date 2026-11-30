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
