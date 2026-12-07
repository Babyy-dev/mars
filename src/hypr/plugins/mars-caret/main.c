// mars-caret: tells mars-emoji where the text caret is, and types for it and mars-dictate.
//
// Wayland doesn't let one program see another app's caret. Apps do send it to the
// compositor (text-input-v3: GTK, Qt, Firefox/Zen, Ghostty; text-input-v1: Electron/Chromium
// with --enable-wayland-ime --wayland-text-input-version=1, as its v3 never sends it), but Hyprland only asks for it while an input method is
// registered. So this registers as one (input-method-v2) and does little an IME
// normally does: no keyboard grab, and it types only what mars-emoji asks (below). It writes
//
//   $XDG_RUNTIME_DIR/mars-caret   "<active> <x> <y> <w> <h>\n"
//
// active = a text field has focus; x y w h = its caret, in logical px relative to
// the focused window's surface. The rectangle arrives on an input-popup surface
// (the box an IME would draw its candidate list in); ours is an empty 1x1
// transparent one that ignores the pointer.
//
// It also types for mars-emoji, on $XDG_RUNTIME_DIR/mars-caret.sock: a client sends
// UTF-8 text and shuts down its write side, then reads "ok" or "no". The text is
// committed (commit_string) into the next text field to activate within WAIT_MS, i.e.
// the app's, once the picker closes and focus returns to it; "no" if none does (an app
// without text-input: X11, a non-text widget), and mars-emoji types it with wtype.
// That's needed for Chromium/Electron: they keep a key event's text as one UTF-16 unit,
// so wtype's keysym for an emoji above U+FFFF (most of them) arrives cut to its low 16
// bits, a private-use character drawn as a box. A commit is plain UTF-8.
//
// mars-dictate uses the same socket with a verb first ("\1now\n", "\1preedit\n"; see
// verb_request): text for the field that's active right now, its words in progress, and
// the text around its cursor ("\1around\n", to see what the user changed in a dictation),
// never for a password or PIN field.
//
// Only one input method can be registered at a time: with fcitx5/ibus running this
// exits ("unavailable"), and mars-emoji falls back to the pointer and wtype.

#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>

#include "input-method-unstable-v2-client-protocol.h"

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct wl_seat *seat;
static struct zwp_input_method_manager_v2 *manager;

#define WAIT_MS 400  // for the app's text field to activate once the picker closes

static struct zwp_input_method_v2 *im;
static int pending_active, active, deactivated;
static uint32_t serial;  // done events so far; commit() echoes it
static int waiting_fd = -1;  // a client whose text goes to the next activation
static char waiting_text[4096];
static long long waiting_until;
static int rect[4];
static char path[4096], tmp_path[4112];
static int unavailable;
// the text around the active field's cursor, as the app last sent it (text-input-v3's
// surrounding text: up to 4000 bytes; apps that don't send it leave have_around 0)
static char around[4096], pending_around[4096];
static uint32_t around_cursor, pending_cursor;
static int have_around, pending_have_around, sensitive, pending_sensitive;
// how many of each event the field sent since it activated, for "\1stats" (what an app
// sends differs: Electron's text-input-v1 is not GTK's v3)
static unsigned n_activate, n_surrounding, n_content, n_done;

static long long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000LL + t.tv_nsec / 1000000;
}

static void reply(const char *answer) {
    if (waiting_fd < 0)
        return;
    if (write(waiting_fd, answer, strlen(answer)) < 0) {}
    close(waiting_fd);
    waiting_fd = -1;
}

static void write_state(void) {
    FILE *f = fopen(tmp_path, "w");
    if (!f)
        return;
    fprintf(f, "%d %d %d %d %d\n", active, rect[0], rect[1], rect[2], rect[3]);
    fclose(f);
    rename(tmp_path, path);
}

// ── input method ───────────────────────────────────────────────────────
static void im_activate(void *data, struct zwp_input_method_v2 *im) {
    (void)data; (void)im;
    pending_active = 1;
    pending_have_around = pending_sensitive = 0;
    n_activate++;
    n_surrounding = n_content = n_done = 0;  // a new field: nothing known about it yet
}
static void im_deactivate(void *data, struct zwp_input_method_v2 *im) {
    (void)data; (void)im;
    pending_active = 0;
    deactivated = 1;
}
static void im_surrounding_text(void *data, struct zwp_input_method_v2 *im, const char *text, uint32_t cursor,
                                uint32_t anchor) {
    (void)data; (void)im; (void)anchor;
    n_surrounding++;
    snprintf(pending_around, sizeof pending_around, "%s", text);
    pending_cursor = cursor;
    pending_have_around = 1;
}
static void im_text_change_cause(void *data, struct zwp_input_method_v2 *im, uint32_t cause) {
    (void)data; (void)im; (void)cause;
}
static void im_content_type(void *data, struct zwp_input_method_v2 *im, uint32_t hint, uint32_t purpose) {
    (void)data; (void)im;
    // text-input-v3: hint sensitive_data 0x80, purpose password 8, pin 9
    n_content++;
    pending_sensitive = (hint & 0x80) || purpose == 8 || purpose == 9;
}
static void im_done(void *data, struct zwp_input_method_v2 *im_) {
    (void)data; (void)im_;
    serial++;
    n_done++;
    // a field (newly) activated: not one that was already active, e.g. the picker's search
    int fresh = pending_active && (!active || deactivated);
    deactivated = 0;
    have_around = pending_have_around && pending_active;
    sensitive = pending_sensitive;
    if (have_around) {
        memcpy(around, pending_around, sizeof around);
        around_cursor = pending_cursor;
    }
    if (pending_active != active) {
        active = pending_active;
        write_state();
    }
    if (fresh && waiting_fd >= 0) {
        zwp_input_method_v2_commit_string(im, waiting_text);
        zwp_input_method_v2_commit(im, serial);
        reply("ok\n");
    }
}
static void im_unavailable(void *data, struct zwp_input_method_v2 *im) {
    (void)data; (void)im;
    unavailable = 1;
}
static const struct zwp_input_method_v2_listener im_listener = {
    .activate = im_activate,
    .deactivate = im_deactivate,
    .surrounding_text = im_surrounding_text,
    .text_change_cause = im_text_change_cause,
    .content_type = im_content_type,
    .done = im_done,
    .unavailable = im_unavailable,
};

static void popup_rectangle(void *data, struct zwp_input_popup_surface_v2 *popup, int32_t x, int32_t y,
                            int32_t w, int32_t h) {
    (void)data; (void)popup;
    rect[0] = x, rect[1] = y, rect[2] = w, rect[3] = h;
    write_state();
}
static const struct zwp_input_popup_surface_v2_listener popup_listener = {
    .text_input_rectangle = popup_rectangle,
};

// ── requests (mars-emoji) ──────────────────────────────────────────────
static int listen_socket(const char *sock_path) {
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    if (fd < 0 || strlen(sock_path) >= sizeof addr.sun_path)
        return -1;
    strcpy(addr.sun_path, sock_path);
    unlink(sock_path);
    if (bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0 || listen(fd, 4) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

// "\1VERB\n" + text, for mars-dictate: into the field that's active right now, which
// never lost focus (no waiting for an activation). "now": commit the text (any text shown
// in progress goes with it); "preedit": show the text as in progress (underlined, not yet
// typed), replacing what was shown; "around": answers "ok <cursor>\n<text>", the text around
// the cursor and the cursor's byte offset in it. "no" when no text field is active, or for
// "around" when the app doesn't send that text or the field is a password's.
static void verb_request(int fd, char *text) {
    char *payload = strchr(text, '\n');
    if (payload)
        *payload++ = 0;
    else
        payload = "";
    const char *verb = text + 1, *answer = "no\n";
    if (active && !strcmp(verb, "now")) {
        zwp_input_method_v2_commit_string(im, payload);
        zwp_input_method_v2_commit(im, serial);
        answer = "ok\n";
    } else if (!strcmp(verb, "stats")) {  // counts only, never text
        char out[160];
        int n = snprintf(out, sizeof out, "ok active=%d activations=%u since: done=%u surrounding=%u content_type=%u rect=%dx%d\n",
                         active, n_activate, n_done, n_surrounding, n_content, rect[2], rect[3]);
        if (write(fd, out, n) < 0) {}
        close(fd);
        return;
    } else if (active && !strcmp(verb, "around")) {
        if (have_around && !sensitive) {
            char head[32];
            int n = snprintf(head, sizeof head, "ok %u\n", around_cursor);
            if (write(fd, head, n) < 0 || write(fd, around, strlen(around)) < 0) {}
        } else if (write(fd, "no\n", 3) < 0) {}
        close(fd);
        return;
    } else if (active && !strcmp(verb, "preedit")) {
        int len = strlen(payload);
        zwp_input_method_v2_set_preedit_string(im, payload, len, len);
        zwp_input_method_v2_commit(im, serial);
        answer = "ok\n";
    }
    if (write(fd, answer, strlen(answer)) < 0) {}
    close(fd);
}

static void accept_request(int lfd) {
    int fd = accept4(lfd, NULL, NULL, SOCK_CLOEXEC);
    if (fd < 0)
        return;
    char text[sizeof waiting_text];
    size_t len = 0;
    struct pollfd p = {fd, POLLIN, 0};
    while (len < sizeof text - 1 && poll(&p, 1, 200) > 0) {  // the client sends it at once
        ssize_t n = read(fd, text + len, sizeof text - 1 - len);
        if (n <= 0)
            break;
        len += n;
    }
    text[len] = 0;
    if (!len) {
        close(fd);
        return;
    }
    if (text[0] == '\1') {
        verb_request(fd, text);
        return;
    }
    reply("no\n");  // superseded
    memcpy(waiting_text, text, len + 1);
    waiting_fd = fd;
    waiting_until = now_ms() + WAIT_MS;
}

// ── globals ────────────────────────────────────────────────────────────
static void registry_global(void *data, struct wl_registry *reg, uint32_t name, const char *iface, uint32_t ver) {
    (void)data; (void)ver;
    if (!strcmp(iface, wl_compositor_interface.name))
        compositor = wl_registry_bind(reg, name, &wl_compositor_interface, 4);
    else if (!strcmp(iface, wl_shm_interface.name))
        shm = wl_registry_bind(reg, name, &wl_shm_interface, 1);
    else if (!strcmp(iface, wl_seat_interface.name) && !seat)
        seat = wl_registry_bind(reg, name, &wl_seat_interface, 1);
    else if (!strcmp(iface, zwp_input_method_manager_v2_interface.name))
        manager = wl_registry_bind(reg, name, &zwp_input_method_manager_v2_interface, 1);
}
static void registry_remove(void *data, struct wl_registry *reg, uint32_t name) {
    (void)data; (void)reg; (void)name;
}
static const struct wl_registry_listener registry_listener = {registry_global, registry_remove};

// a 1x1 fully transparent buffer, so the popup surface counts as mapped
static struct wl_buffer *transparent_pixel(void) {
    int fd = memfd_create("mars-caret", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, 4) < 0)
        return NULL;
    uint32_t *px = mmap(NULL, 4, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (px == MAP_FAILED)
        return NULL;
    *px = 0;  // ARGB 0: transparent
    munmap(px, 4);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, 4);
    struct wl_buffer *buf = wl_shm_pool_create_buffer(pool, 0, 1, 1, 4, WL_SHM_FORMAT_ARGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    return buf;
}

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    const char *runtime = getenv("XDG_RUNTIME_DIR");
    snprintf(path, sizeof path, "%s/mars-caret", runtime ? runtime : "/tmp");
    snprintf(tmp_path, sizeof tmp_path, "%s.tmp", path);

    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fprintf(stderr, "mars-caret: can't connect to Wayland\n");
        return 1;
    }
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!compositor || !shm || !seat || !manager) {
        fprintf(stderr, "mars-caret: compositor lacks input-method-v2\n");
        return 1;
    }

    im = zwp_input_method_manager_v2_get_input_method(manager, seat);
    zwp_input_method_v2_add_listener(im, &im_listener, NULL);

    struct wl_surface *surface = wl_compositor_create_surface(compositor);
    struct wl_region *empty = wl_compositor_create_region(compositor);
    wl_surface_set_input_region(surface, empty);  // clicks go straight through
    wl_region_destroy(empty);
    struct zwp_input_popup_surface_v2 *popup = zwp_input_method_v2_get_input_popup_surface(im, surface);
    zwp_input_popup_surface_v2_add_listener(popup, &popup_listener, NULL);
    struct wl_buffer *buf = transparent_pixel();
    if (buf)
        wl_surface_attach(surface, buf, 0, 0);
    wl_surface_commit(surface);

    char sock_path[4112];
    snprintf(sock_path, sizeof sock_path, "%s.sock", path);
    int lfd = listen_socket(sock_path);
    if (lfd < 0)
        fprintf(stderr, "mars-caret: can't listen on %s: %s\n", sock_path, strerror(errno));

    write_state();
    int wl_fd = wl_display_get_fd(display);
    while (!unavailable) {
        while (wl_display_prepare_read(display) != 0)
            if (wl_display_dispatch_pending(display) < 0)
                goto out;
        if (wl_display_flush(display) < 0 && errno != EAGAIN) {
            wl_display_cancel_read(display);
            break;
        }
        struct pollfd p[2] = {{wl_fd, POLLIN, 0}, {lfd, POLLIN, 0}};
        long long wait = waiting_fd < 0 ? -1 : waiting_until - now_ms();
        int n = poll(p, lfd < 0 ? 1 : 2, wait < 0 && waiting_fd >= 0 ? 0 : (int)wait);
        if (n > 0 && p[0].revents) {
            if (wl_display_read_events(display) < 0)
                break;
        } else {
            wl_display_cancel_read(display);
        }
        if (wl_display_dispatch_pending(display) < 0)
            break;
        if (lfd >= 0 && n > 0 && (p[1].revents & POLLIN))
            accept_request(lfd);
        if (waiting_fd >= 0 && now_ms() >= waiting_until)
            reply("no\n");
    }
out:
    reply("no\n");
    if (lfd >= 0)
        unlink(sock_path);
    if (unavailable)
        fprintf(stderr, "mars-caret: another input method is running (fcitx5/ibus?)\n");
    active = 0;
    write_state();
    return unavailable ? 2 : 1;
}
