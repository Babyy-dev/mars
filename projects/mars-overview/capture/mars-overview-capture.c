// mars-overview-capture: live pictures of some windows, as GPU buffers, for mars-overview.
//
//   mars-overview-capture <socket fd> <toplevel identifier>...
//
// For each window (its ext-foreign-toplevel-list identifier, which is Hyprland's stableId)
// this opens an ext-image-copy-capture session and keeps capturing into two dmabufs
// allocated with GBM. After the first frame the compositor only answers a capture once the
// window has changed, so a still window costs nothing. Each buffer's fds go to the overview
// once (MSG_BUFFER, SCM_RIGHTS); after that a new frame is a small MSG_FRAME, and the
// overview sends MSG_RELEASE once GTK is done with a buffer. The copy stays on the GPU: no
// readback, no pixels through this process. Exits when the socket closes.

#define _GNU_SOURCE
#include <drm_fourcc.h>
#include <errno.h>
#include <fcntl.h>
#include <gbm.h>
#include <poll.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xf86drm.h>

#include <time.h>

#include "ext-foreign-toplevel-list-v1-client-protocol.h"
#include "ext-image-capture-source-v1-client-protocol.h"
#include "ext-image-copy-capture-v1-client-protocol.h"
#include "linux-dmabuf-v1-client-protocol.h"

// Per window: one GTK shows, one the overview holds back for its frame rate (gpu.py pace),
// one the compositor fills. Hyprland (0.57) fills a capture only when it redraws the screen,
// and fills every capture waiting at that redraw. So a capture is asked for only once the
// window is due (the interval argument): asked for on every free buffer, each of the
// overview's redraws re-rendered every window, hidden ones included, and the overview threw
// most of those frames away. The overview redraws a pixel at the frame rate (gpu.Pulse), so
// a capture that's due is filled at the next one.
#define NBUF 3
#define MAX_OLD 8   // buffers from before a resize, still lent to the overview
#define MAX_MODS 64

enum { MSG_BUFFER = 1, MSG_FRAME = 2, MSG_GONE = 3, MSG_DROP = 4 };
enum { MSG_RELEASE = 1 };

struct msg {  // to the overview; MSG_BUFFER carries n_planes fds
	uint32_t type, win, buf, width, height, fourcc, n_planes, pad;
	uint64_t modifier;
	uint32_t strides[4], offsets[4];
};
struct reply {  // from the overview
	uint32_t type, win, buf;
};

struct buf {
	uint32_t id;  // 0: empty slot
	struct gbm_bo *bo;
	struct wl_buffer *wl;
	bool lent;    // in a MSG_FRAME the overview hasn't released yet
};

struct win {
	uint32_t idx;
	const char *ident;
	struct ext_foreign_toplevel_handle_v1 *handle;
	struct ext_image_capture_source_v1 *source;
	struct ext_image_copy_capture_session_v1 *session;
	struct ext_image_copy_capture_frame_v1 *frame;  // in flight
	struct buf *capturing;
	// buffer constraints, collected until `done`
	uint32_t width, height, fourcc;
	uint64_t mods[MAX_MODS];
	int n_mods;
	bool batch_fresh;
	struct buf bufs[NBUF];
	struct buf old[MAX_OLD];
	bool gone;
	int64_t last_ms;  // when its last frame was ready: the next capture waits for interval_ms
	bool waiting;     // a capture is due later (main loop's poll timeout)
};

static int sock = -1;
static struct wl_display *display;
static struct ext_foreign_toplevel_list_v1 *toplevels;
static struct ext_foreign_toplevel_image_capture_source_manager_v1 *sources;
static struct ext_image_copy_capture_manager_v1 *captures;
static struct zwp_linux_dmabuf_v1 *dmabuf;
static struct gbm_device *gbm;
static struct win *wins;
static uint32_t n_wins;
static uint32_t next_buf_id = 1;
static int64_t interval_ms;

static int64_t now_ms(void) {
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static void send_msg(struct msg *m, int *fds, int n) {
	struct iovec iov = {m, sizeof *m};
	union {
		char buf[CMSG_SPACE(sizeof(int) * 4)];
		struct cmsghdr align;
	} cbuf;
	struct msghdr mh = {.msg_iov = &iov, .msg_iovlen = 1};
	if (n > 0) {
		memset(&cbuf, 0, sizeof cbuf);
		mh.msg_control = cbuf.buf;
		mh.msg_controllen = CMSG_SPACE(sizeof(int) * n);
		struct cmsghdr *c = CMSG_FIRSTHDR(&mh);
		c->cmsg_level = SOL_SOCKET;
		c->cmsg_type = SCM_RIGHTS;
		c->cmsg_len = CMSG_LEN(sizeof(int) * n);
		memcpy(CMSG_DATA(c), fds, sizeof(int) * n);
	}
	if (sendmsg(sock, &mh, MSG_NOSIGNAL) < 0)
		exit(0);  // the overview is gone
}

static void send_simple(uint32_t type, uint32_t win, uint32_t buf) {
	struct msg m = {.type = type, .win = win, .buf = buf};
	send_msg(&m, NULL, 0);
}

static bool open_gbm(dev_t dev) {
	if (gbm)
		return true;
	drmDevicePtr d;
	if (drmGetDeviceFromDevId(dev, 0, &d) != 0)
		return false;
	const char *node = (d->available_nodes & (1 << DRM_NODE_RENDER)) ? d->nodes[DRM_NODE_RENDER]
	                                                                   : d->nodes[DRM_NODE_PRIMARY];
	int fd = open(node, O_RDWR | O_CLOEXEC);
	drmFreeDevice(&d);
	if (fd < 0)
		return false;
	gbm = gbm_create_device(fd);
	return gbm != NULL;
}

static void destroy_buf(struct win *w, struct buf *b) {
	if (!b->id)
		return;
	if (b->wl)
		wl_buffer_destroy(b->wl);
	if (b->bo)
		gbm_bo_destroy(b->bo);
	send_simple(MSG_DROP, w->idx, b->id);
	memset(b, 0, sizeof *b);
}

static bool alloc_buf(struct win *w, struct buf *b) {
	// Linear when offered: GTK can import it on any renderer, even by mapping it.
	uint64_t linear = DRM_FORMAT_MOD_LINEAR;
	bool has_linear = false;
	for (int i = 0; i < w->n_mods; i++)
		has_linear |= w->mods[i] == linear;
	b->bo = has_linear
		? gbm_bo_create_with_modifiers2(gbm, w->width, w->height, w->fourcc, &linear, 1, GBM_BO_USE_RENDERING)
		: gbm_bo_create_with_modifiers2(gbm, w->width, w->height, w->fourcc, w->mods, w->n_mods, GBM_BO_USE_RENDERING);
	if (!b->bo)
		return false;
	int n = gbm_bo_get_plane_count(b->bo);
	if (n < 1 || n > 4) {
		gbm_bo_destroy(b->bo);
		b->bo = NULL;
		return false;
	}
	uint64_t mod = gbm_bo_get_modifier(b->bo);
	b->id = next_buf_id++;
	struct msg m = {.type = MSG_BUFFER, .win = w->idx, .buf = b->id, .width = w->width,
	                .height = w->height, .fourcc = w->fourcc, .n_planes = n, .modifier = mod};
	int fds[4];
	struct zwp_linux_buffer_params_v1 *params = zwp_linux_dmabuf_v1_create_params(dmabuf);
	for (int i = 0; i < n; i++) {
		fds[i] = gbm_bo_get_fd_for_plane(b->bo, i);
		if (fds[i] < 0) {
			for (int j = 0; j < i; j++)
				close(fds[j]);
			zwp_linux_buffer_params_v1_destroy(params);
			gbm_bo_destroy(b->bo);
			memset(b, 0, sizeof *b);
			return false;
		}
		m.strides[i] = gbm_bo_get_stride_for_plane(b->bo, i);
		m.offsets[i] = gbm_bo_get_offset(b->bo, i);
		zwp_linux_buffer_params_v1_add(params, fds[i], i, m.offsets[i], m.strides[i], mod >> 32, mod & 0xffffffff);
	}
	b->wl = zwp_linux_buffer_params_v1_create_immed(params, w->width, w->height, w->fourcc, 0);
	zwp_linux_buffer_params_v1_destroy(params);
	send_msg(&m, fds, n);  // the kernel and libwayland keep their own copies of the fds
	for (int i = 0; i < n; i++)
		close(fds[i]);
	return true;
}

static void try_capture(struct win *w);

static void frame_transform(void *data, struct ext_image_copy_capture_frame_v1 *f, uint32_t t) {}
static void frame_damage(void *data, struct ext_image_copy_capture_frame_v1 *f, int32_t x, int32_t y,
                         int32_t width, int32_t height) {}
static void frame_presentation_time(void *data, struct ext_image_copy_capture_frame_v1 *f, uint32_t hi,
                                    uint32_t lo, uint32_t ns) {}

static void frame_ready(void *data, struct ext_image_copy_capture_frame_v1 *f) {
	struct win *w = data;
	ext_image_copy_capture_frame_v1_destroy(f);
	w->frame = NULL;
	struct buf *b = w->capturing;
	w->capturing = NULL;
	if (b && b->id) {
		b->lent = true;
		send_simple(MSG_FRAME, w->idx, b->id);
	}
	w->last_ms = now_ms();
	try_capture(w);
}

static void frame_failed(void *data, struct ext_image_copy_capture_frame_v1 *f, uint32_t reason) {
	struct win *w = data;
	ext_image_copy_capture_frame_v1_destroy(f);
	w->frame = NULL;
	w->capturing = NULL;
	if (reason == EXT_IMAGE_COPY_CAPTURE_FRAME_V1_FAILURE_REASON_STOPPED) {
		w->gone = true;
		send_simple(MSG_GONE, w->idx, 0);
		return;
	}
	// buffer_constraints: new constraints and a `done` are on their way, which reallocates
	if (reason != EXT_IMAGE_COPY_CAPTURE_FRAME_V1_FAILURE_REASON_BUFFER_CONSTRAINTS)
		try_capture(w);
}

static const struct ext_image_copy_capture_frame_v1_listener frame_listener = {
	.transform = frame_transform,
	.damage = frame_damage,
	.presentation_time = frame_presentation_time,
	.ready = frame_ready,
	.failed = frame_failed,
};

static void try_capture(struct win *w) {
	if (w->gone || w->frame || !w->session)
		return;
	w->waiting = now_ms() < w->last_ms + interval_ms;
	if (w->waiting)
		return;  // the main loop calls again when it's due
	struct buf *b = NULL;
	for (int i = 0; i < NBUF; i++)
		if (w->bufs[i].id && !w->bufs[i].lent)
			b = &w->bufs[i];
	if (!b)
		return;  // all with the overview: the next release starts the next capture
	w->capturing = b;
	w->frame = ext_image_copy_capture_session_v1_create_frame(w->session);
	ext_image_copy_capture_frame_v1_add_listener(w->frame, &frame_listener, w);
	ext_image_copy_capture_frame_v1_attach_buffer(w->frame, b->wl);
	ext_image_copy_capture_frame_v1_damage_buffer(w->frame, 0, 0, w->width, w->height);
	ext_image_copy_capture_frame_v1_capture(w->frame);
}

static void fresh_batch(struct win *w) {
	if (w->batch_fresh) {
		w->batch_fresh = false;
		w->fourcc = 0;
		w->n_mods = 0;
	}
}

static void session_buffer_size(void *data, struct ext_image_copy_capture_session_v1 *s, uint32_t width,
                                uint32_t height) {
	struct win *w = data;
	fresh_batch(w);
	w->width = width;
	w->height = height;
}

static void session_shm_format(void *data, struct ext_image_copy_capture_session_v1 *s, uint32_t format) {}

static void session_dmabuf_device(void *data, struct ext_image_copy_capture_session_v1 *s, struct wl_array *dev) {
	if (dev->size == sizeof(dev_t))
		open_gbm(*(dev_t *)dev->data);
}

static void session_dmabuf_format(void *data, struct ext_image_copy_capture_session_v1 *s, uint32_t format,
                                  struct wl_array *mods) {
	struct win *w = data;
	fresh_batch(w);
	// ARGB keeps a translucent window translucent; XRGB otherwise. Anything else: skip.
	bool better = format == DRM_FORMAT_ARGB8888 || (format == DRM_FORMAT_XRGB8888 && w->fourcc != DRM_FORMAT_ARGB8888);
	if (!better)
		return;
	w->fourcc = format;
	w->n_mods = 0;
	uint64_t *m;
	wl_array_for_each(m, mods) if (w->n_mods < MAX_MODS) w->mods[w->n_mods++] = *m;
}

static void session_done(void *data, struct ext_image_copy_capture_session_v1 *s) {
	struct win *w = data;
	w->batch_fresh = true;
	// A frame still in flight would be filling a buffer about to go: cancel it first.
	if (w->frame) {
		ext_image_copy_capture_frame_v1_destroy(w->frame);
		w->frame = NULL;
		w->capturing = NULL;
	}
	// New constraints: buffers the overview still shows wait in `old` for their release.
	for (int i = 0; i < NBUF; i++) {
		struct buf *b = &w->bufs[i];
		if (!b->id)
			continue;
		if (b->lent) {
			for (int j = 0; j < MAX_OLD; j++)
				if (!w->old[j].id) {
					w->old[j] = *b;
					memset(b, 0, sizeof *b);
					break;
				}
		}
		destroy_buf(w, b);  // not lent, or no room left in `old`
	}
	if (!gbm || !w->fourcc || !w->n_mods || !w->width) {
		fprintf(stderr, "mars-overview-capture: %s: no usable dmabuf format\n", w->ident);
		w->gone = true;
		send_simple(MSG_GONE, w->idx, 0);
		return;
	}
	for (int i = 0; i < NBUF; i++)
		if (!alloc_buf(w, &w->bufs[i])) {
			fprintf(stderr, "mars-overview-capture: %s: buffer allocation failed\n", w->ident);
			w->gone = true;
			send_simple(MSG_GONE, w->idx, 0);
			return;
		}
	try_capture(w);
}

static void session_stopped(void *data, struct ext_image_copy_capture_session_v1 *s) {
	struct win *w = data;
	w->gone = true;
	send_simple(MSG_GONE, w->idx, 0);
}

static const struct ext_image_copy_capture_session_v1_listener session_listener = {
	.buffer_size = session_buffer_size,
	.shm_format = session_shm_format,
	.dmabuf_device = session_dmabuf_device,
	.dmabuf_format = session_dmabuf_format,
	.done = session_done,
	.stopped = session_stopped,
};

// ---- finding the windows ----------------------------------------------------------------

static void handle_closed(void *data, struct ext_foreign_toplevel_handle_v1 *h) {}
static void handle_done(void *data, struct ext_foreign_toplevel_handle_v1 *h) {}
static void handle_title(void *data, struct ext_foreign_toplevel_handle_v1 *h, const char *t) {}
static void handle_app_id(void *data, struct ext_foreign_toplevel_handle_v1 *h, const char *a) {}

static void handle_identifier(void *data, struct ext_foreign_toplevel_handle_v1 *h, const char *ident) {
	for (uint32_t i = 0; i < n_wins; i++)
		if (!wins[i].handle && strcmp(wins[i].ident, ident) == 0) {
			wins[i].handle = h;
			return;
		}
	ext_foreign_toplevel_handle_v1_destroy(h);  // not one of ours
}

static const struct ext_foreign_toplevel_handle_v1_listener handle_listener = {
	.closed = handle_closed,
	.done = handle_done,
	.title = handle_title,
	.app_id = handle_app_id,
	.identifier = handle_identifier,
};

static void list_toplevel(void *data, struct ext_foreign_toplevel_list_v1 *l, struct ext_foreign_toplevel_handle_v1 *h) {
	ext_foreign_toplevel_handle_v1_add_listener(h, &handle_listener, NULL);
}
static void list_finished(void *data, struct ext_foreign_toplevel_list_v1 *l) {}

static const struct ext_foreign_toplevel_list_v1_listener list_listener = {
	.toplevel = list_toplevel,
	.finished = list_finished,
};

static void registry_global(void *data, struct wl_registry *r, uint32_t name, const char *iface, uint32_t version) {
	if (strcmp(iface, ext_foreign_toplevel_list_v1_interface.name) == 0)
		toplevels = wl_registry_bind(r, name, &ext_foreign_toplevel_list_v1_interface, 1);
	else if (strcmp(iface, ext_foreign_toplevel_image_capture_source_manager_v1_interface.name) == 0)
		sources = wl_registry_bind(r, name, &ext_foreign_toplevel_image_capture_source_manager_v1_interface, 1);
	else if (strcmp(iface, ext_image_copy_capture_manager_v1_interface.name) == 0)
		captures = wl_registry_bind(r, name, &ext_image_copy_capture_manager_v1_interface, 1);
	else if (strcmp(iface, zwp_linux_dmabuf_v1_interface.name) == 0 && version >= 3)
		dmabuf = wl_registry_bind(r, name, &zwp_linux_dmabuf_v1_interface, 3);
}
static void registry_remove(void *data, struct wl_registry *r, uint32_t name) {}
static const struct wl_registry_listener registry_listener = {registry_global, registry_remove};

// ---- the overview's replies -------------------------------------------------------------

static void on_reply(const struct reply *r) {
	if (r->type != MSG_RELEASE || r->win >= n_wins)
		return;
	struct win *w = &wins[r->win];
	for (int i = 0; i < NBUF; i++)
		if (w->bufs[i].id == r->buf) {
			w->bufs[i].lent = false;
			try_capture(w);
			return;
		}
	for (int j = 0; j < MAX_OLD; j++)
		if (w->old[j].id == r->buf)
			destroy_buf(w, &w->old[j]);
}

int main(int argc, char **argv) {
	if (argc < 4) {
		fprintf(stderr, "usage: mars-overview-capture <socket fd> <interval ms> <toplevel identifier>...\n");
		return 2;
	}
	sock = atoi(argv[1]);
	interval_ms = atoll(argv[2]);
	n_wins = argc - 3;
	wins = calloc(n_wins, sizeof *wins);
	for (uint32_t i = 0; i < n_wins; i++) {
		wins[i].idx = i;
		wins[i].ident = argv[i + 3];
		wins[i].batch_fresh = true;
	}

	display = wl_display_connect(NULL);
	if (!display) {
		fprintf(stderr, "mars-overview-capture: no Wayland display\n");
		return 1;
	}
	struct wl_registry *registry = wl_display_get_registry(display);
	wl_registry_add_listener(registry, &registry_listener, NULL);
	wl_display_roundtrip(display);
	if (!toplevels || !sources || !captures || !dmabuf) {
		fprintf(stderr, "mars-overview-capture: compositor lacks a needed protocol\n");
		return 1;
	}
	ext_foreign_toplevel_list_v1_add_listener(toplevels, &list_listener, NULL);
	wl_display_roundtrip(display);  // the toplevels
	wl_display_roundtrip(display);  // their identifiers
	ext_foreign_toplevel_list_v1_stop(toplevels);  // no need to hear about new windows

	for (uint32_t i = 0; i < n_wins; i++) {
		struct win *w = &wins[i];
		if (!w->handle) {
			w->gone = true;
			send_simple(MSG_GONE, w->idx, 0);
			continue;
		}
		w->source = ext_foreign_toplevel_image_capture_source_manager_v1_create_source(sources, w->handle);
		w->session = ext_image_copy_capture_manager_v1_create_session(captures, w->source, 0);
		ext_image_copy_capture_session_v1_add_listener(w->session, &session_listener, w);
	}

	struct pollfd pfd[2] = {{wl_display_get_fd(display), POLLIN, 0}, {sock, POLLIN, 0}};
	for (;;) {
		while (wl_display_prepare_read(display) != 0)
			wl_display_dispatch_pending(display);
		wl_display_flush(display);
		int timeout = -1;  // until the next window is due
		int64_t now = now_ms();
		for (uint32_t i = 0; i < n_wins; i++)
			if (wins[i].waiting) {
				int64_t left = wins[i].last_ms + interval_ms - now;
				left = left < 0 ? 0 : left;
				if (timeout < 0 || left < timeout)
					timeout = (int)left;
			}
		if (poll(pfd, 2, timeout) < 0) {
			wl_display_cancel_read(display);
			if (errno == EINTR)
				continue;
			return 1;
		}
		if (pfd[0].revents & POLLIN) {
			if (wl_display_read_events(display) < 0)
				return 1;
		} else {
			wl_display_cancel_read(display);
		}
		if (pfd[0].revents & (POLLERR | POLLHUP))
			return 1;
		wl_display_dispatch_pending(display);
		if (pfd[1].revents & (POLLIN | POLLHUP | POLLERR)) {
			struct reply r;
			for (;;) {
				ssize_t n = recv(sock, &r, sizeof r, MSG_DONTWAIT);
				if (n == 0)
					return 0;  // the overview closed: done
				if (n < 0)
					break;
				if (n == sizeof r)
					on_reply(&r);
			}
			if (pfd[1].revents & (POLLHUP | POLLERR))
				return 0;
		}
		for (uint32_t i = 0; i < n_wins; i++)
			if (wins[i].waiting)
				try_capture(&wins[i]);
	}
}
