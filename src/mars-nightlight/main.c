#include <errno.h>
#include <limits.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/inotify.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>

#include "hyprland-ctm-control-v1-client-protocol.h"
#include "schedule.h"
#include "zone.h"

#define FADE_NS 700000000LL
#define FRAME_NS 8333333LL
#define RETRY_SECONDS 2
#define MAX_OUTPUTS 16
#define NS_PER_SECOND 1000000000LL
#define REDRAW_HOLD_NS 150000000LL
#define PREVIEW_HOLD_NS 2000000000LL
#define BARELY_MIRED 12.0
#define ZONEINFO_DIR "/usr/share/zoneinfo"
#define LOCALTIME_DIR "/etc"
#define LOCALTIME_NAME "localtime"

struct output {
    uint32_t name;
    struct wl_output *proxy;
};

enum fd_slot {
    FD_WAYLAND,
    FD_LISTEN,
    FD_SIGNAL,
    FD_FRAME,
    FD_SCHEDULE,
    FD_RETRY,
    FD_REDRAW,
    FD_PREVIEW,
    FD_ZONE,
    FD_COUNT
};

struct nightlight {
    struct wl_display *display;
    struct wl_registry *registry;
    struct hyprland_ctm_control_manager_v1 *ctm;
    uint32_t ctm_name;
    uint32_t ctm_version;
    bool told_blocked;
    struct output outputs[MAX_OUTPUTS];
    int output_count;

    struct config config;
    struct place place;
    char config_path[512];

    struct hold hold;
    char override_path[512];

    double shown;
    double fade_from;
    double fade_to;
    long long fade_started;
    bool fading;

    bool previewing;
    double preview;

    wl_fixed_t sent[3];
    bool must_send;
    int light_on;
    char state_path[512];
    char state_line[256];
    char hypr_socket[512];
    int restore_damage_tracking;
    bool redrawing;
    char socket_path[512];

    struct pollfd fds[FD_COUNT];
    bool quit;
};

static double ease_out_cubic(double t) {
    double u = 1.0 - t;
    return 1.0 - u * u * u;
}

static long long monotonic_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * NS_PER_SECOND + ts.tv_nsec;
}

static void arm_relative(int fd, long long first_ns, long long interval_ns) {
    struct itimerspec spec = {
        .it_value = {first_ns / NS_PER_SECOND, first_ns % NS_PER_SECOND},
        .it_interval = {interval_ns / NS_PER_SECOND, interval_ns % NS_PER_SECOND},
    };
    timerfd_settime(fd, 0, &spec, NULL);
}

static void disarm(int fd) {
    struct itimerspec spec = {0};
    timerfd_settime(fd, 0, &spec, NULL);
}

static int connect_to(const char *path);

static bool ask_hyprland(const struct nightlight *n, const char *request, char *reply, size_t size) {
    int fd = connect_to(n->hypr_socket);
    if (fd < 0)
        return false;
    struct timeval wait = {0, 200000};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof wait);
    size_t len = strlen(request), got = 0;
    bool ok = write(fd, request, len) == (ssize_t)len;
    while (ok && got + 1 < size) {
        ssize_t r = read(fd, reply + got, size - 1 - got);
        if (r <= 0)
            break;
        got += r;
    }
    reply[got] = '\0';
    close(fd);
    return ok && got > 0;
}

static void set_damage_tracking(const struct nightlight *n, int mode) {
    char request[96], reply[64];
    snprintf(request, sizeof request, "/eval hl.config({ debug = { damage_tracking = %d } })", mode);
    ask_hyprland(n, request, reply, sizeof reply);
}

static void begin_full_redraws(struct nightlight *n) {
    arm_relative(n->fds[FD_REDRAW].fd, REDRAW_HOLD_NS, 0);
    if (n->redrawing || !n->hypr_socket[0])
        return;
    char reply[64];
    int mode;
    n->redrawing = true;
    n->restore_damage_tracking = -1;
    if (!ask_hyprland(n, "/getoption debug:damage_tracking", reply, sizeof reply) ||
        sscanf(reply, "int: %d", &mode) != 1 || mode == 0)
        return;
    n->restore_damage_tracking = mode;
    set_damage_tracking(n, 0);
}

static void end_full_redraws(struct nightlight *n) {
    if (n->redrawing && n->restore_damage_tracking >= 0)
        set_damage_tracking(n, n->restore_damage_tracking);
    n->redrawing = false;
}

static void send_shade(struct nightlight *n) {
    if (!n->ctm || n->output_count == 0)
        return;
    double gains[3];
    shade_gains(n->shown, gains);
    wl_fixed_t fixed[3];
    bool same = !n->must_send;
    for (int i = 0; i < 3; i++) {
        fixed[i] = wl_fixed_from_double(gains[i]);
        same = same && fixed[i] == n->sent[i];
    }
    if (same)
        return;
    begin_full_redraws(n);
    wl_fixed_t zero = wl_fixed_from_int(0);
    for (int i = 0; i < n->output_count; i++)
        hyprland_ctm_control_manager_v1_set_ctm_for_output(n->ctm, n->outputs[i].proxy, fixed[0], zero, zero, zero,
                                                           fixed[1], zero, zero, zero, fixed[2]);
    hyprland_ctm_control_manager_v1_commit(n->ctm);
    memcpy(n->sent, fixed, sizeof fixed);
    n->must_send = false;
}

static bool barely_differs(double a, double b) {
    return fabs(a - b) < BARELY_MIRED;
}

static void move_to(struct nightlight *n, double target) {
    if (n->fading && barely_differs(n->fade_to, target) && !barely_differs(n->fade_from, target)) {
        n->fade_to = target;
        return;
    }
    if (!n->fading && barely_differs(n->shown, target)) {
        n->shown = target;
        send_shade(n);
        return;
    }
    n->fade_from = n->shown;
    n->fade_to = target;
    n->fade_started = monotonic_ns();
    if (!n->fading)
        arm_relative(n->fds[FD_FRAME].fd, 1, FRAME_NS);
    n->fading = true;
}

static void step_fade(struct nightlight *n) {
    double progress = (double)(monotonic_ns() - n->fade_started) / FADE_NS;
    if (progress >= 1.0) {
        n->shown = n->fade_to;
        n->fading = false;
        disarm(n->fds[FD_FRAME].fd);
    } else {
        n->shown = n->fade_from + (n->fade_to - n->fade_from) * ease_out_cubic(progress);
    }
    send_shade(n);
}

static char *trimmed(char *text) {
    text += strspn(text, " \t");
    size_t len = strlen(text);
    while (len > 0 && strchr(" \t\r\n", text[len - 1]))
        text[--len] = '\0';
    return text;
}

static bool zone_place(struct place *place) {
    char target[PATH_MAX], zone[256];
    ssize_t len = readlink(LOCALTIME_DIR "/" LOCALTIME_NAME, target, sizeof target - 1);
    if (len <= 0)
        return false;
    target[len] = '\0';
    if (!zone_from_link(target, zone, sizeof zone) ||
        !zone_point(ZONEINFO_DIR, zone, &place->latitude, &place->longitude))
        return false;
    place->known = true;
    return true;
}

static void load_settings(struct nightlight *n) {
    config_defaults(&n->config);
    FILE *f = fopen(n->config_path, "r");
    if (f) {
        char line[256];
        int number = 0;
        while (fgets(line, sizeof line, f)) {
            number++;
            char *start = trimmed(line);
            if (*start == '#' || *start == '\0')
                continue;
            char *equals = strchr(start, '=');
            if (equals)
                *equals = '\0';
            if (!equals || !config_set(&n->config, trimmed(start), trimmed(equals + 1)))
                fprintf(stderr, "mars-nightlight: %s:%d: bad line, using the default\n", n->config_path, number);
        }
        fclose(f);
    }
    n->place = config_place(&n->config);
    if (!n->place.known && !zone_place(&n->place))
        n->place = (struct place){false, 0.0, 0.0};
}

static void make_parent(const char *path) {
    char dir[512];
    snprintf(dir, sizeof dir, "%s", path);
    char *slash = strrchr(dir, '/');
    if (slash) {
        *slash = '\0';
        mkdir(dir, 0755);
    }
}

static bool write_atomically(const char *path, const char *text) {
    char partial[600];
    snprintf(partial, sizeof partial, "%s.new", path);
    FILE *f = fopen(partial, "w");
    if (!f)
        return false;
    fputs(text, f);
    if (fclose(f) == 0 && rename(partial, path) == 0)
        return true;
    unlink(partial);
    return false;
}

static void save_override(const struct nightlight *n) {
    if (n->hold.kind == HOLD_NONE) {
        unlink(n->override_path);
        return;
    }
    make_parent(n->override_path);
    char line[64];
    snprintf(line, sizeof line, "%s %lld\n", n->hold.kind == HOLD_ON ? "on" : "off", (long long)n->hold.until);
    write_atomically(n->override_path, line);
}

static void load_override(struct nightlight *n) {
    n->hold = (struct hold){HOLD_NONE, 0};
    FILE *f = fopen(n->override_path, "r");
    if (!f)
        return;
    char line[64] = {0}, word[4] = {0};
    long long until = 0;
    int used = 0;
    bool kept = fgets(line, sizeof line, f) && sscanf(line, "%3s %lld%n", word, &until, &used) == 2 &&
                *trimmed(line + used) == '\0' && until >= 0 &&
                (strcmp(word, "on") == 0 || strcmp(word, "off") == 0);
    fclose(f);
    if (!kept) {
        unlink(n->override_path);
        return;
    }
    n->hold = (struct hold){strcmp(word, "on") == 0 ? HOLD_ON : HOLD_OFF, (time_t)until};
}

static const char *until_word(const struct plan *p) {
    if (p->until == 0)
        return "none";
    switch (p->until_is) {
    case EDGE_SUNSET:
        return "sunset";
    case EDGE_SUNRISE:
        return "sunrise";
    default:
        return "time";
    }
}

static void write_state(struct nightlight *n, const struct plan *p) {
    char line[sizeof n->state_line];
    snprintf(line, sizeof line,
             "on=%d until=%lld until_is=%s until_sun=%lld held=%d sunset=%lld sunrise=%lld place=%d\n", p->on,
             (long long)p->until, until_word(p), (long long)p->until_sun, p->held, (long long)p->sunset,
             (long long)p->sunrise, n->place.known);
    if (strcmp(line, n->state_line) == 0)
        return;
    if (write_atomically(n->state_path, line))
        snprintf(n->state_line, sizeof n->state_line, "%s", line);
}

static void refresh(struct nightlight *n) {
    struct plan p = shade_at(&n->config, &n->place, n->hold, time(NULL));
    if (p.hold.kind != n->hold.kind || p.hold.until != n->hold.until) {
        n->hold = p.hold;
        save_override(n);
    }
    move_to(n, n->previewing ? n->preview : p.mired);
    n->light_on = p.on;
    write_state(n, &p);
    struct itimerspec at = {.it_value = {p.next_wake, 0}};
    timerfd_settime(n->fds[FD_SCHEDULE].fd, TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET, &at, NULL);
}

static void reload(struct nightlight *n) {
    tzset();
    load_settings(n);
    n->hold = hold_again(&n->config, &n->place, n->hold, time(NULL));
    save_override(n);
    refresh(n);
}

static void set_wanted(struct nightlight *n, bool on) {
    n->hold = hold_for(&n->config, &n->place, on, time(NULL));
    save_override(n);
    refresh(n);
}

static void show_preview(struct nightlight *n, double kelvin) {
    if (!(kelvin >= WARMEST_KELVIN))
        kelvin = WARMEST_KELVIN;
    if (kelvin > NEUTRAL_KELVIN)
        kelvin = NEUTRAL_KELVIN;
    n->previewing = true;
    n->preview = 1e6 / kelvin;
    arm_relative(n->fds[FD_PREVIEW].fd, PREVIEW_HOLD_NS, 0);
    move_to(n, n->preview);
}

static void end_preview(struct nightlight *n) {
    n->previewing = false;
    refresh(n);
}

static bool zone_changed(int fd) {
    char buffer[4096] __attribute__((aligned(__alignof__(struct inotify_event))));
    bool changed = false;
    ssize_t got;
    while ((got = read(fd, buffer, sizeof buffer)) > 0) {
        for (char *at = buffer; at < buffer + got;) {
            const struct inotify_event *event = (const struct inotify_event *)at;
            changed = changed || (event->len && strcmp(event->name, LOCALTIME_NAME) == 0);
            at += sizeof *event + event->len;
        }
    }
    return changed;
}

static int zone_watch(void) {
    int fd = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    if (fd >= 0 && inotify_add_watch(fd, LOCALTIME_DIR, IN_CREATE | IN_MOVED_TO | IN_DELETE | IN_CLOSE_WRITE) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

static void ctm_blocked(void *data, struct hyprland_ctm_control_manager_v1 *ctm) {
    struct nightlight *n = data;
    if (!n->told_blocked)
        fprintf(stderr, "mars-nightlight: another program holds the screen's colour (hyprsunset?); waiting\n");
    n->told_blocked = true;
    hyprland_ctm_control_manager_v1_destroy(ctm);
    n->ctm = NULL;
    arm_relative(n->fds[FD_RETRY].fd, RETRY_SECONDS * NS_PER_SECOND, 0);
}

static const struct hyprland_ctm_control_manager_v1_listener ctm_listener = {.blocked = ctm_blocked};

static void bind_ctm(struct nightlight *n) {
    n->ctm = wl_registry_bind(n->registry, n->ctm_name, &hyprland_ctm_control_manager_v1_interface, n->ctm_version);
    hyprland_ctm_control_manager_v1_add_listener(n->ctm, &ctm_listener, n);
    n->must_send = true;
    send_shade(n);
}

static void global_added(void *data, struct wl_registry *registry, uint32_t name, const char *interface,
                         uint32_t version) {
    struct nightlight *n = data;
    if (strcmp(interface, wl_output_interface.name) == 0 && n->output_count < MAX_OUTPUTS) {
        n->outputs[n->output_count++] = (struct output){name, wl_registry_bind(registry, name, &wl_output_interface, 1)};
        n->must_send = true;
        send_shade(n);
    } else if (strcmp(interface, hyprland_ctm_control_manager_v1_interface.name) == 0) {
        n->ctm_name = name;
        n->ctm_version = version < 2 ? version : 2;
        bind_ctm(n);
    }
}

static void global_removed(void *data, struct wl_registry *registry, uint32_t name) {
    (void)registry;
    struct nightlight *n = data;
    for (int i = 0; i < n->output_count; i++) {
        if (n->outputs[i].name != name)
            continue;
        wl_output_destroy(n->outputs[i].proxy);
        n->outputs[i] = n->outputs[--n->output_count];
        return;
    }
    if (n->ctm && name == n->ctm_name) {
        hyprland_ctm_control_manager_v1_destroy(n->ctm);
        n->ctm = NULL;
    }
}

static const struct wl_registry_listener registry_listener = {.global = global_added, .global_remove = global_removed};

static int socket_address(struct sockaddr_un *addr, const char *path) {
    memset(addr, 0, sizeof *addr);
    addr->sun_family = AF_UNIX;
    if (strlen(path) >= sizeof addr->sun_path)
        return -1;
    strcpy(addr->sun_path, path);
    return 0;
}

static int connect_to(const char *path) {
    struct sockaddr_un addr;
    if (socket_address(&addr, path) < 0)
        return -1;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0)
        return -1;
    if (connect(fd, (struct sockaddr *)&addr, sizeof addr) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

static void answer(struct nightlight *n) {
    int client = accept4(n->fds[FD_LISTEN].fd, NULL, NULL, SOCK_CLOEXEC);
    if (client < 0)
        return;
    struct timeval wait = {0, 200000};
    setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof wait);
    char line[64] = {0};
    ssize_t got = read(client, line, sizeof line - 1);
    if (got > 0) {
        line[strcspn(line, "\r\n")] = '\0';
        char *argument = line + strcspn(line, " \t");
        if (*argument)
            *argument++ = '\0';
        argument = trimmed(argument);
        char *end = NULL;
        double kelvin = strtod(argument, &end);
        if (strcmp(line, "on") == 0)
            set_wanted(n, true);
        else if (strcmp(line, "off") == 0)
            set_wanted(n, false);
        else if (strcmp(line, "toggle") == 0)
            set_wanted(n, n->light_on != 1);
        else if (strcmp(line, "reload") == 0)
            reload(n);
        else if (strcmp(line, "preview") == 0 && end != argument && *end == '\0')
            show_preview(n, kelvin);
        const char *reply = n->light_on == 1 ? "on\n" : "off\n";
        if (write(client, reply, strlen(reply)) < 0)
            fprintf(stderr, "mars-nightlight: reply: %s\n", strerror(errno));
    }
    close(client);
}

static int listen_on(const char *path) {
    struct sockaddr_un addr;
    if (socket_address(&addr, path) < 0)
        return -1;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (fd < 0)
        return -1;
    unlink(path);
    if (bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0 || listen(fd, 8) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

static int signal_fd(void) {
    sigset_t mask;
    sigemptyset(&mask);
    sigaddset(&mask, SIGTERM);
    sigaddset(&mask, SIGINT);
    sigaddset(&mask, SIGHUP);
    sigprocmask(SIG_BLOCK, &mask, NULL);
    return signalfd(-1, &mask, SFD_CLOEXEC | SFD_NONBLOCK);
}

static void on_signal(struct nightlight *n) {
    struct signalfd_siginfo info;
    while (read(n->fds[FD_SIGNAL].fd, &info, sizeof info) == sizeof info) {
        if (info.ssi_signo == SIGHUP)
            reload(n);
        else
            n->quit = true;
    }
}

static void drain(int fd) {
    uint64_t expirations;
    while (read(fd, &expirations, sizeof expirations) > 0)
        ;
}

static bool pump_wayland(struct nightlight *n) {
    while (wl_display_prepare_read(n->display) != 0)
        if (wl_display_dispatch_pending(n->display) < 0)
            return false;
    if (wl_display_flush(n->display) < 0 && errno != EAGAIN) {
        wl_display_cancel_read(n->display);
        return false;
    }
    if (poll(n->fds, FD_COUNT, -1) < 0) {
        wl_display_cancel_read(n->display);
        return errno == EINTR;
    }
    if (n->fds[FD_WAYLAND].revents & (POLLIN | POLLERR | POLLHUP)) {
        if (wl_display_read_events(n->display) < 0)
            return false;
    } else {
        wl_display_cancel_read(n->display);
    }
    return wl_display_dispatch_pending(n->display) >= 0;
}

static int run_daemon(struct nightlight *n) {
    int existing = connect_to(n->socket_path);
    if (existing >= 0) {
        close(existing);
        return 0;
    }
    n->display = wl_display_connect(NULL);
    if (!n->display) {
        fprintf(stderr, "mars-nightlight: no Wayland display\n");
        return 1;
    }
    n->fds[FD_WAYLAND] = (struct pollfd){wl_display_get_fd(n->display), POLLIN, 0};
    n->fds[FD_LISTEN] = (struct pollfd){listen_on(n->socket_path), POLLIN, 0};
    n->fds[FD_SIGNAL] = (struct pollfd){signal_fd(), POLLIN, 0};
    n->fds[FD_FRAME] = (struct pollfd){timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC | TFD_NONBLOCK), POLLIN, 0};
    n->fds[FD_SCHEDULE] = (struct pollfd){timerfd_create(CLOCK_REALTIME, TFD_CLOEXEC | TFD_NONBLOCK), POLLIN, 0};
    n->fds[FD_RETRY] = (struct pollfd){timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC | TFD_NONBLOCK), POLLIN, 0};
    n->fds[FD_REDRAW] = (struct pollfd){timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC | TFD_NONBLOCK), POLLIN, 0};
    n->fds[FD_PREVIEW] = (struct pollfd){timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC | TFD_NONBLOCK), POLLIN, 0};
    n->fds[FD_ZONE] = (struct pollfd){zone_watch(), POLLIN, 0};
    for (int i = 0; i < FD_COUNT; i++) {
        if (n->fds[i].fd < 0) {
            fprintf(stderr, "mars-nightlight: setup failed: %s\n", strerror(errno));
            return 1;
        }
    }

    n->shown = neutral_mired();
    n->must_send = true;
    n->light_on = -1;
    load_settings(n);
    load_override(n);
    n->hold = hold_again(&n->config, &n->place, n->hold, time(NULL));
    save_override(n);
    n->registry = wl_display_get_registry(n->display);
    wl_registry_add_listener(n->registry, &registry_listener, n);
    wl_display_roundtrip(n->display);
    if (!n->ctm_name) {
        fprintf(stderr, "mars-nightlight: the compositor has no hyprland_ctm_control_manager_v1\n");
        return 1;
    }
    refresh(n);

    while (!n->quit && pump_wayland(n)) {
        if (n->fds[FD_LISTEN].revents & POLLIN)
            answer(n);
        if (n->fds[FD_SIGNAL].revents & POLLIN)
            on_signal(n);
        if (n->fds[FD_FRAME].revents & POLLIN) {
            drain(n->fds[FD_FRAME].fd);
            if (n->fading)
                step_fade(n);
        }
        if (n->fds[FD_SCHEDULE].revents & POLLIN) {
            drain(n->fds[FD_SCHEDULE].fd);
            refresh(n);
        }
        if (n->fds[FD_RETRY].revents & POLLIN) {
            drain(n->fds[FD_RETRY].fd);
            if (!n->ctm)
                bind_ctm(n);
        }
        if (n->fds[FD_REDRAW].revents & POLLIN) {
            drain(n->fds[FD_REDRAW].fd);
            end_full_redraws(n);
        }
        if (n->fds[FD_PREVIEW].revents & POLLIN) {
            drain(n->fds[FD_PREVIEW].fd);
            end_preview(n);
        }
        if ((n->fds[FD_ZONE].revents & POLLIN) && zone_changed(n->fds[FD_ZONE].fd))
            reload(n);
    }

    unlink(n->socket_path);
    unlink(n->state_path);
    if (n->ctm) {
        begin_full_redraws(n);
        hyprland_ctm_control_manager_v1_destroy(n->ctm);
        wl_display_roundtrip(n->display);
        nanosleep(&(struct timespec){0, REDRAW_HOLD_NS}, NULL);
    }
    end_full_redraws(n);
    wl_display_disconnect(n->display);
    return 0;
}

static int run_command(struct nightlight *n, const char *request) {
    int fd = connect_to(n->socket_path);
    if (fd < 0) {
        fprintf(stderr, "mars-nightlight: not running (start it with --daemon)\n");
        return 1;
    }
    char line[64];
    int len = snprintf(line, sizeof line, "%s\n", request);
    char reply[16] = {0};
    bool ok = len < (int)sizeof line && write(fd, line, len) == len && read(fd, reply, sizeof reply - 1) > 0;
    close(fd);
    if (!ok) {
        fprintf(stderr, "mars-nightlight: no answer\n");
        return 1;
    }
    fputs(reply, stdout);
    return 0;
}

static void usage(void) {
    fputs("usage: mars-nightlight --daemon | on | off | toggle | status | reload | preview KELVIN\n", stderr);
}

static void state_file(char *path, size_t size, const char *variable, const char *fallback, const char *name) {
    const char *base = getenv(variable);
    if (base && *base)
        snprintf(path, size, "%s/mars/%s", base, name);
    else
        snprintf(path, size, "%s/%s/mars/%s", getenv("HOME"), fallback, name);
}

int main(int argc, char **argv) {
    signal(SIGPIPE, SIG_IGN);
    if (argc < 2 || argc > 3) {
        usage();
        return 2;
    }
    const char *runtime = getenv("XDG_RUNTIME_DIR");
    if (!runtime || !*runtime) {
        fputs("mars-nightlight: XDG_RUNTIME_DIR is not set\n", stderr);
        return 1;
    }
    static struct nightlight n;
    snprintf(n.socket_path, sizeof n.socket_path, "%s/mars-nightlight.sock", runtime);
    snprintf(n.state_path, sizeof n.state_path, "%s/mars-nightlight.state", runtime);
    const char *instance = getenv("HYPRLAND_INSTANCE_SIGNATURE");
    if (instance && *instance)
        snprintf(n.hypr_socket, sizeof n.hypr_socket, "%s/hypr/%s/.socket.sock", runtime, instance);
    state_file(n.config_path, sizeof n.config_path, "XDG_STATE_HOME", ".local/state", "nightlight.conf");
    state_file(n.override_path, sizeof n.override_path, "XDG_STATE_HOME", ".local/state", "nightlight-override");

    if (argc == 2 && strcmp(argv[1], "--daemon") == 0)
        return run_daemon(&n);
    if (argc == 3 && strcmp(argv[1], "preview") == 0) {
        char request[48];
        snprintf(request, sizeof request, "preview %.15s", argv[2]);
        return run_command(&n, request);
    }
    const char *words[] = {"on", "off", "toggle", "status", "reload"};
    for (size_t i = 0; argc == 2 && i < sizeof words / sizeof *words; i++)
        if (strcmp(argv[1], words[i]) == 0)
            return run_command(&n, words[i]);
    usage();
    return 2;
}
