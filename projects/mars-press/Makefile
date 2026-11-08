# Build:   make
# Install: make install   (copies to ~/.local/share/mars/plugins, safe while loaded)
# Load:    hyprctl plugin load ~/.local/share/mars/plugins/mars-press.so
# Rebuild after every Hyprland update; a stale build refuses to load (no crash).

CXX      ?= g++
CXXFLAGS ?= -O2
CXXFLAGS += -shared -fPIC -std=c++2b -Wall -Wextra -s
# Default symbol visibility is required: Hyprland's globals (g_pHyprRenderer etc.)
# are C++ inline variables in its headers, and only resolve to the running
# compositor's copies when visible. -fvisibility=hidden gives the plugin its own
# null copies and crashes. Internal names stay private via an anonymous namespace.
ifeq ($(CXX),g++)
    CXXFLAGS += --no-gnu-unique
endif
PKGS     = pixman-1 libdrm hyprland pangocairo libinput libudev wayland-server xkbcommon
DEST     = $(HOME)/.local/share/mars/plugins

all: mars-press.so

mars-press.so: main.cpp Makefile $(wildcard /usr/include/hyprland/src/version.h)
	$(CXX) $(CXXFLAGS) main.cpp -o $@ `pkg-config --cflags $(PKGS)`

install: mars-press.so
	install -Dm755 mars-press.so $(DEST)/mars-press.so

clean:
	rm -f mars-press.so

.PHONY: all install clean
