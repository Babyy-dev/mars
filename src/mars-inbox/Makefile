# mars-inbox: the messaging daemons (one binary, `mars-inbox <service>`). setup.sh runs
# `make install` detached: the first build compiles ~400 crates (minutes), later ones
# only what changed. The build tree lives in the cache, not in the repo.
BIN    = $(HOME)/.local/bin
TARGET = $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/mars/inbox-target

all:
	cargo build --release --locked --target-dir $(TARGET)

install: all
	install -Dm755 $(TARGET)/release/mars-inbox $(BIN)/mars-inbox.new
	mv -f $(BIN)/mars-inbox.new $(BIN)/mars-inbox

test:
	cargo test --release --target-dir $(TARGET)

.PHONY: all install test
