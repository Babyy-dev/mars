CC     ?= cc
CFLAGS ?= -O2
CFLAGS += -std=c11 -Wall -Wextra -Wconversion
BIN     = $(HOME)/.local/share/mars/libexec

all: mars-gio-launch

mars-gio-launch: launch.c
	$(CC) $(CFLAGS) -s -o $@ $<

install: mars-gio-launch
	install -Dm755 mars-gio-launch $(BIN)/mars-gio-launch

clean:
	rm -f mars-gio-launch

.PHONY: all install clean
