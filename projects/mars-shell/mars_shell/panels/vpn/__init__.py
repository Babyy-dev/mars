"""mars-vpn: WireGuard VPNs (Mullvad, Proton, your own server), from the waybar shield.

  mars-vpn                    toggle the panel (in mars-shell)
  mars-vpn up [PLACE]         connect: a server name, or "Mullvad/SE", "Mullvad/SE/Stockholm"
  mars-vpn down               disconnect
  mars-vpn toggle             up if down, down if up
  mars-vpn import FILE...     add WireGuard configs, .conf or .zip (asks for your password;
                              the panel's Add Servers… picks them for you)
  mars-vpn remove NAME...     delete servers (asks for your password)
  mars-vpn killswitch on|off  block everything outside the tunnel while a VPN is meant to be up
  mars-vpn auto on|off        connect by itself on Wi-Fi that isn't trusted
  mars-vpn trust|untrust [SSID]   (default: the current Wi-Fi)
  mars-vpn status             one line
  mars-vpn waybar             the bar module (follows the file the daemon writes)
  mars-vpn daemon             the background half (mars-vpn-daemon.service)

Servers are wg-quick configs in /etc/wireguard, one file per server. Get them from
  Mullvad  mullvad.net/account/wireguard-config  (Linux > Generate key > All countries: a zip)
  Proton   account.protonvpn.com/downloads > WireGuard configuration (one server per file)
or write one for your own server. The panel shows places, not files: picking a country or
city pings a few of its servers and connects to the fastest. Connecting is
`systemctl start wg-quick@NAME`, which the polkit rule in ~/stow/root/etc/polkit-1/rules.d
allows without a password; adding and removing go through /etc/mars/vpn-helper (pkexec).

"Connected" means data came back through the tunnel. WireGuard brings its interface up at
once whether or not the server answers, so until something returns it's "Connecting…", and
after VERIFY_FOR seconds of silence "Not responding".

Daemon (event-driven: asleep unless a link, Wi-Fi or state change wakes it; while connected
it also looks at the tunnel's counters every few seconds):
  - Connects on Wi-Fi you haven't trusted (to the place last used), and disconnects again
    on a trusted one if it was what connected.
  - Notices a tunnel that drops or stops answering, says so, and reconnects with backoff.
  - With the kill switch on, the block stays in place through a drop (that's the point).
  - Writes the bar's JSON to $XDG_RUNTIME_DIR/mars-vpn/bar.json, which the waybar module
    follows with tail -F, so the bar costs no process of its own beyond tail.

State lives in ~/.local/state/mars/vpn.json; Mullvad's city names in vpn-places.json.

Modules: state (files, notifications), places (servers grouped into countries and cities),
tunnel (status, connect, kill switch), network (Wi-Fi, the exit IP), files (import, remove),
daemon, waybar, and panel (the only one that needs GTK).
"""
