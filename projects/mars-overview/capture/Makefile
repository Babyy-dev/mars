# mars-overview-capture: live window pictures for mars-overview (see the .c file).
#   make -C projects/mars-overview/capture
# Output goes to build/ (ignored by git); the overview looks for it there.

PROTOCOLS := $(shell pkg-config --variable=pkgdatadir wayland-protocols)
XMLS := \
	$(PROTOCOLS)/staging/ext-foreign-toplevel-list/ext-foreign-toplevel-list-v1.xml \
	$(PROTOCOLS)/staging/ext-image-capture-source/ext-image-capture-source-v1.xml \
	$(PROTOCOLS)/staging/ext-image-copy-capture/ext-image-copy-capture-v1.xml \
	$(PROTOCOLS)/stable/linux-dmabuf/linux-dmabuf-v1.xml
B := build
HEADERS := $(patsubst %.xml,$(B)/%-client-protocol.h,$(notdir $(XMLS)))
SOURCES := $(patsubst %.xml,$(B)/%-protocol.c,$(notdir $(XMLS)))
CFLAGS ?= -O2 -g
CFLAGS += -std=c11 -Wall -Wextra -Wno-unused-parameter -I$(B) $(shell pkg-config --cflags wayland-client gbm libdrm)
LDLIBS := $(shell pkg-config --libs wayland-client gbm libdrm)

$(B)/mars-overview-capture: mars-overview-capture.c $(HEADERS) $(SOURCES)
	$(CC) $(CFLAGS) -o $@ mars-overview-capture.c $(SOURCES) $(LDLIBS)

$(B)/%-client-protocol.h: | $(B)
	wayland-scanner client-header $(filter %/$*.xml,$(XMLS)) $@

$(B)/%-protocol.c: | $(B)
	wayland-scanner private-code $(filter %/$*.xml,$(XMLS)) $@

$(B):
	mkdir -p $@

clean:
	rm -rf $(B)

.PHONY: clean
