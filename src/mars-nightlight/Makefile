# mars-nightlight: the night light (main.c). Fades the screen warmer through Hyprland's CTM
# protocol, one whole-screen step per frame, on the schedule in ~/.config/mars/nightlight.conf.
#   mars-nightlight --daemon             holds the screen's colour (hypr autostart.lua)
#   mars-nightlight on|off|toggle|status prints "on" or "off"
# hyprland-ctm-control-v1.xml is vendored from hyprland-protocols (only a build dependency of
# Hyprland, so not installed).
# setup.sh runs `make install`; install -C keeps an unchanged binary, so the running daemon
# isn't restarted (a restart shows the screen untinted for a moment).
CC     ?= cc
CFLAGS ?= -O2
CFLAGS += -std=c11 -Wall -Wextra -D_GNU_SOURCE
BIN     = $(HOME)/.local/bin
PROTO   = hyprland-ctm-control-v1

all: mars-nightlight

$(PROTO)-client-protocol.h: $(PROTO).xml
	wayland-scanner client-header $< $@

$(PROTO)-protocol.c: $(PROTO).xml
	wayland-scanner private-code $< $@

mars-nightlight: main.c $(PROTO)-protocol.c $(PROTO)-client-protocol.h Makefile
	$(CC) $(CFLAGS) -s -I. main.c $(PROTO)-protocol.c -o $@ `pkg-config --cflags --libs wayland-client` -lm

install: mars-nightlight
	install -C -Dm755 mars-nightlight $(BIN)/mars-nightlight

clean:
	rm -f mars-nightlight $(PROTO)-client-protocol.h $(PROTO)-protocol.c

.PHONY: all install clean
