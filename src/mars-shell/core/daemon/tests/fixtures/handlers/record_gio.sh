#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
fixture="$here/gio"
golden="$here/gio_mime.tsv"
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
update-desktop-database "$fixture/data/applications"
cut -f1 "$golden" | while read -r mime; do
    env -i PATH=/usr/bin HOME="$home" LC_ALL=C GIO_USE_VFS=local \
        XDG_CONFIG_HOME="$fixture/config" XDG_CONFIG_DIRS="$fixture/etc" \
        XDG_DATA_HOME="$fixture/data-home" XDG_DATA_DIRS="$fixture/data" \
        XDG_CURRENT_DESKTOP=Hyprland gio mime "$mime" |
        awk -v mime="$mime" '
            /^Default application/ { chosen = $NF }
            /^Recommended applications:/ { listing = 1; next }
            /^[^\t]/ { listing = 0 }
            listing { sub(/^\t/, ""); recommended = recommended (recommended == "" ? "" : ",") $0 }
            END { printf "%s\t%s\t%s\n", mime, chosen, recommended }
        '
done > "$golden.new"
mv "$golden.new" "$golden"
