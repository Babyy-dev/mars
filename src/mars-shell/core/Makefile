BIN    = $(HOME)/.local/bin
TARGET = $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/mars/core-target

all:
	cargo build --release --locked --target-dir $(TARGET)

test:
	cargo test --profile quick --target-dir $(TARGET)

.PHONY: all test
