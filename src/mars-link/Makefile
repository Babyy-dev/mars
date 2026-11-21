# mars-link: the laptop daemon (`mars-link`, the daemon crate). setup.sh runs install.sh, which
# runs `make install` detached: the first build compiles ~200 crates (a few minutes), later ones
# only what changed. The build tree lives in the cache, not in the repo. The Android library
# (android/) is built on its own, for the app (android/CONTEXT.md).
BIN    = $(HOME)/.local/bin
TARGET = $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/mars/link-target

all:
	cargo build --release --locked --target-dir $(TARGET) -p mars-link

install: all
	install -Dm755 $(TARGET)/release/mars-link $(BIN)/mars-link.new
	mv -f $(BIN)/mars-link.new $(BIN)/mars-link

check:
	tools/check

.PHONY: all install check
