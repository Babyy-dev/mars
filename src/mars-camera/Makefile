# mars-camera: the laptop camera for every app, through a v4l2loopback device.
#   mars-camera          holds the loopback device; starts the stream when an app reads it,
#                        stops it 1.5 s after the last one stops (mars-camera.service)
#   mars-camera-stream   the camera pipeline: Intel's HAL (intel.sh builds it) where the IPU7
#                        driver is loaded, libcamera otherwise; the picture settings in
#                        ~/.config/mars/camera.conf apply live
# setup.sh runs `make install`; install -C keeps unchanged binaries in place.
CC     ?= cc
CFLAGS ?= -O2
CFLAGS += -std=c11 -Wall -Wextra -D_GNU_SOURCE
BIN     = $(HOME)/.local/bin

all: mars-camera mars-camera-stream

mars-camera: monitor.c camera.h Makefile
	$(CC) $(CFLAGS) -s monitor.c -o $@

denoise.o: denoise.c denoise.h Makefile
	$(CC) $(CFLAGS) -O3 -march=native -c denoise.c -o $@

mars-camera-stream: stream.c camera.h denoise.h denoise.o Makefile
	$(CC) $(CFLAGS) -s stream.c denoise.o -o $@ `pkg-config --cflags --libs gstreamer-1.0 gstreamer-video-1.0 gio-2.0 gio-unix-2.0`

install: all
	install -C -Dm755 mars-camera $(BIN)/mars-camera
	install -C -Dm755 mars-camera-stream $(BIN)/mars-camera-stream

clean:
	rm -f mars-camera mars-camera-stream denoise.o

.PHONY: all install clean
