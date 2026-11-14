# mars-shell-send: the ~1 ms way to talk to the running shell, either one (send.c). setup.sh runs `make install`.
CC     ?= cc
CFLAGS ?= -O2
CFLAGS += -std=c11 -Wall -Wextra -D_DEFAULT_SOURCE
BIN     = $(HOME)/.local/bin

all: mars-shell-send

mars-shell-send: send.c
	$(CC) $(CFLAGS) -s -o $@ $<

install: mars-shell-send
	install -Dm755 mars-shell-send $(BIN)/mars-shell-send

clean:
	rm -f mars-shell-send

.PHONY: all install clean
