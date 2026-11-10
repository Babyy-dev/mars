"""mars-wifi: the Wi-Fi panel behind the bar's Wi-Fi icon (it replaced iwgtk).

  mars-wifi [PAGE]    toggle the panel, opening on PAGE: other, saved, details (the
                      joined network's) or hotspot

Everything goes through iwd's D-Bus API (net.connman.iwd), which members of wheel may
use without a password. iwd's changes arrive as signals, so nothing polls it except the
link numbers (signal, bitrate) while the panel shows them.

  the switch            the radio (the adapter too, if it was off)
  a network             join it; when iwd needs a password it's asked for in that row
                        (the panel is iwd's agent for the joins it starts)
  the joined network    signal, band, speed, addresses; Auto-Join, Disconnect, Forget
  Other Network…        a hidden network by name, or WPS push-button
  Saved Networks        everything iwd remembers, each with Auto-Join and Forget
  Personal Hotspot      share the connection: on/off, name, password, QR code, who's on
                        it, blocking a device (root's side: root/etc/mars/hotspot)

Esc steps back (out of a password, then a page), then closes.

iwd.py is the D-Bus client and how its numbers read (no GTK); panel.py is the panel and
its main page, pages.py the other pages, actions.py what clicks and iwd's agent calls do,
hotspot_page.py the hotspot's page and hotspot.py its settings and state (no GTK).
"""
