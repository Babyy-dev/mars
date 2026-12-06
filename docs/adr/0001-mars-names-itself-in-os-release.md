# Mars names itself in os-release

Programs that show which system they run on (fastfetch, `hostnamectl`, the console login
banner, About pages, boot messages) read `/etc/os-release`, and it said Arch Linux. Mars
installs its own `/etc/os-release` with `ID=mars` and `ID_LIKE=arch`, so every one of those
programs names Mars without its own setting. The `/etc` file overrides `/usr/lib/os-release`,
which the `filesystem` package owns and replaces on updates; the `/etc` path is only a symlink
that systemd-tmpfiles makes when nothing is there, so no update touches ours.

`ID_LIKE=arch` keeps tools that decide by distribution family (installers, `distro`-style
libraries) treating the machine as Arch. A tool that tests for `ID=arch` exactly no longer
does; that is the cost of the name. Setting each fetch tool's logo and OS line in its own
config was rejected: it covers one program at a time and leaves the system saying Arch to the
rest. A fetch tool's ASCII logo for `ID=mars` comes from that tool's built-in logo list, so the
logo goes upstream to the tool, not into a config here. Until fastfetch carries it, a
system-wide default (`root/etc/xdg/fastfetch`) and a logo file in fastfetch's logo folder stand
in, and both are deleted once a fastfetch release has the logo.
