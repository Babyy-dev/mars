"""mars-bluetooth: the Bluetooth panel behind the bar's Bluetooth icon (it replaced
blueberry).

  mars-bluetooth      toggle the panel

Everything goes through BlueZ's D-Bus API (org.bluez on the system bus), which any local
user may call. BlueZ's changes arrive as signals, so nothing polls it.

  the switch          the adapter's power
  My Devices          paired devices: click to connect or disconnect; the info button
                      opens its details (Connect / Disconnect, Forget, address, type)
  Other Devices       what discovery finds, nearest first (discovery runs only while the
                      panel is open): click to pair, trust and connect. The panel is
                      BlueZ's pairing agent only while a pairing it started runs, and
                      asks for (or shows) the code in that device's row

Esc steps back (out of a code, then a page), then closes.

bluez.py is the D-Bus client and the agent's plumbing (no GTK); panel.py is the panel and
its main page, pages.py the details page, actions.py what clicks and the agent's calls
do, look.py the sizes, glyphs and CSS.
"""
