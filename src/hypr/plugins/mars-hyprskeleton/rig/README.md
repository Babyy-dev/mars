# Test rig

A private headless Hyprland for trying the plugin. It never touches the live session: its own
`XDG_RUNTIME_DIR` (`/tmp/hsk-$UID`), its own instance signature, and every process is stopped by pid.

```sh
make -C ..                 # build the plugin first
./rig start                # Hyprland + HEADLESS-1, the theme wallpaper (swaybg), the plugin loaded
./rig kitty n1             # a client with class n1
./rig h eval 'return hl.plugin.mars_hyprskeleton.reserve("t", nil, "/path/icon.png", "Zen")'
./rig shot out.png         # grim of HEADLESS-1
./rig record out.mkv 3     # wf-recorder, every frame Hyprland draws, for 3 s
./rig stop
```

- `RIG_SLOW=20 ./rig start` slows Hyprland's own animations 20x (the plugin's springs keep real time).
- `RIG_ANIM=0` turns animations off; `./rig start noplugin` skips loading the plugin.
- Logs: `$(./rig dir)/hl.log` (Hyprland, debug on) and `$(./rig dir)/s2.log` (socket2 events, timestamped).
- Why the shim: the headless backend has no allocator without a DRM device, so `aqrender.so`
  (built from `aqrender.c` on start, gitignored) hands it `/dev/dri/renderD128`; libseat and the DRM
  backend are disabled through the environment.
