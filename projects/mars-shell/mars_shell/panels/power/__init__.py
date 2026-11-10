"""mars-power: Galaxy Book power panel (opened from the waybar battery icon).

  mars-power              toggle the panel
  mars-power mode NAME    low-power | quiet | balanced | performance
  mars-power limit N      stop charging at N% (50-100)
  mars-power full-once    charge to 100% this time; the limit comes back on unplug
  mars-power waybar       stream the bar's battery module as JSON
  mars-power daemon       the background half (mars-power-daemon.service)

Panel: battery status (click the health line for a 24h graph and details),
power mode with live CPU power and temperature, charge limit, firmware toggles.
  1-4   pick power mode     Esc / click outside   close

Daemon:
  - Performance while plugged in; on unplug, back to the mode last picked on
    battery. OSD when the mode changes (Fn+F11, plug/unplug).
  - Re-applies the charge limit at login and after a "100% once" charge.
  - Battery saver at 20% (Low power, keyboard light off, screen dimmed) and a
    critical warning at 10%.
  - Notifies when a charger is slow or can't keep up, and after a resume with
    what the sleep cost.
  - Samples the battery every 2 min for the panel's graph.

Everything is plain sysfs (samsung_galaxybook, intel_pstate, RAPL, UCSI).
Writing it needs the udev rule in ~/stow/root/etc/udev/rules.d/70-mars-power.rules
(setup.sh installs it), which gives the wheel group access.
State lives in ~/.local/state/mars/power*.

system.py (sysfs, state, actions) is shared by daemon.py, waybar.py, panel.py and the
command line (__main__.py); only panel.py needs GTK.
"""
