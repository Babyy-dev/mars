#ifndef MARS_CAMERA_H
#define MARS_CAMERA_H

#define CAMERA_WIDTH 1920
#define CAMERA_HEIGHT 1080
#define CAMERA_FRAME_SIZE (CAMERA_WIDTH * CAMERA_HEIGHT * 2)

#define CAMERA_FRAMES_FD 3
#define CAMERA_READY_FD 4
#define CAMERA_GATE_FD 5
#define CAMERA_HELD_FD 6
#define CAMERA_FEED_FD 7

#define CAMERA_GATE_OPEN 'o'
#define CAMERA_GATE_CLOSE 'c'
#define CAMERA_SAID_READY "ready"
#define CAMERA_SAID_HELD "held"
#define CAMERA_SAID_SHUT "shut"
#define CAMERA_REMOTE_FLAG "--remote"
#define CAMERA_KEYFRAME_BIT 0x01
#define CAMERA_AU_HEADER_SIZE 11

#define PREVIEW_WIDTH 960
#define PREVIEW_HEIGHT 540

#define CAMERA_RUNTIME_DIR "mars-camera"
#define CAMERA_PREVIEW_SOCKET "preview"
#define CAMERA_WANT_SOCKET "want"
#define CAMERA_FEED_SOCKET "feed"
#define CAMERA_STATE_FILE "state"
#define CAMERA_SWITCHED_OFF_FILE "switched-off"

#endif
