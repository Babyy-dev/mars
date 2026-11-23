# A device as the webcam (`cameras/`)

The link's half of a phone or tablet camera (`../../../camera`, its CONTEXT.md has the feed socket,
the packets and the record). `Cameras` is a handle to one actor task; `features.rs` hands it
`mars.camera.state` and every camera record (before the JSON parse), `bus.rs` its three methods.
The feed is `$XDG_RUNTIME_DIR/mars-camera/feed`; under `--state` only the socket named by
`MARS_LINK_CAMERA_FEED` (tests), else the camera is off and `SetCameraSource` refused. The
lens picked per device is `camera.json` in the state folder (0600). Nothing ticks: the feed's
reader and writer sleep on the socket, and the only timer is the reconnect (1 s doubling to
30 s), armed only while the feed is closed and a device has a camera to offer.
