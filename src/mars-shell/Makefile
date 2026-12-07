BIN         = $(HOME)/.local/bin
CACHE       = $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/mars
CORE_TARGET = $(CACHE)/shell-core-target
UI_BUILD    = $(CACHE)/shell-ui-build
QML_PLUGINS = $(HOME)/.local/lib/mars/qml

all: core ui

core:
	cd core && cargo build --release --locked --target-dir $(CORE_TARGET) -p mars-core -p mars-core-ctl -p mars-recolour -p mars-depth -p mars-cleanup -p mars-store

ui-tree:
	grep -qsx 'CMAKE_HOME_DIRECTORY:INTERNAL=$(CURDIR)/ui' $(UI_BUILD)/CMakeCache.txt || rm -rf $(UI_BUILD)
	cmake -S ui -B $(UI_BUILD) -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DCMAKE_EXE_LINKER_FLAGS_RELEASE=-s -DCMAKE_SHARED_LINKER_FLAGS_RELEASE=-s -DCMAKE_MODULE_LINKER_FLAGS_RELEASE=-s \
		-DMARS_UI_QML_CACHEGEN=on -DMARS_UI_RIG=off >/dev/null

ui: ui-tree
	cmake --build $(UI_BUILD)

calculator: ui-tree
	cmake --build $(UI_BUILD) --target mars-calculator

install-calculator: calculator
	install -C -Dm755 $(UI_BUILD)/Mars/Calculator/libmars-calculator.so $(QML_PLUGINS)/Mars/Calculator/libmars-calculator.so
	install -C -Dm644 -t $(QML_PLUGINS)/Mars/Calculator $(UI_BUILD)/Mars/Calculator/qmldir $(UI_BUILD)/Mars/Calculator/mars-calculator.qmltypes

install: all install-calculator
	install -C -Dm755 $(CORE_TARGET)/release/mars-core $(BIN)/mars-core
	install -C -Dm755 $(CORE_TARGET)/release/mars-core-ctl $(BIN)/mars-core-ctl
	install -C -Dm755 $(CORE_TARGET)/release/mars-recolour $(BIN)/mars-recolour
	install -C -Dm755 $(CORE_TARGET)/release/mars-depth $(BIN)/mars-depth
	install -C -Dm755 $(CORE_TARGET)/release/mars-cleanup $(BIN)/mars-cleanup
	install -C -Dm755 $(CORE_TARGET)/release/mars-store $(BIN)/mars-store
	install -C -Dm755 $(UI_BUILD)/mars-ui $(BIN)/mars-ui

.PHONY: all core ui-tree ui calculator install-calculator install
