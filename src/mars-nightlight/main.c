#include <errno.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>

#include "hyprland-ctm-control-v1-client-protocol.h"

#define NEUTRAL_KELVIN 6500.0
#define WARMEST_KELVIN 1000.0
#define FORCED_KELVIN 4500.0
#define RAMP_SECONDS 1800
#define RAMP_STEP_SECONDS 5
#define FADE_NS 700000000LL
#define FRAME_NS 8333333LL
#define RETRY_SECONDS 2
#define DAY_SECONDS 86400
#define MAX_POINTS 32
#define MAX_OUTPUTS 16
#define NS_PER_SECOND 1000000000LL
#define REDRAW_HOLD_NS 150000000LL

struct shade {
    double mired;
    double brightness;
};

struct point {
    int second_of_day;
    struct shade shade;
};

struct output {
    uint32_t name;
    struct wl_output *proxy;
};

enum override { FOLLOW, FORCE_ON, FORCE_OFF };

enum fd_slot { FD_WAYLAND, FD_LISTEN, FD_SIGNAL, FD_FRAME, FD_SCHEDULE, FD_RETRY, FD_REDRAW, FD_COUNT };

struct nightlight {
    struct wl_display *display;
    struct wl_registry *registry;
    struct hyprland_ctm_control_manager_v1 *ctm;
    uint32_t ctm_name;
    uint32_t ctm_version;
    bool told_blocked;
    struct output outputs[MAX_OUTPUTS];
    int output_count;

    struct point points[MAX_POINTS];
    int point_count;
    char config_path[512];

    enum override override;
    bool override_set_while_warm;
    time_t override_set_at;
    char override_path[512];

    struct shade shown;
    struct shade fade_from;
    struct shade fade_to;
    long long fade_started;
    bool fading;

    wl_fixed_t sent[3];
    bool must_send;
    int flag_on;
    char flag_path[512];
    char hypr_socket[512];
    int restore_damage_tracking;
    bool redrawing;
    char socket_path[512];

    struct pollfd fds[FD_COUNT];
    bool quit;
};

static const struct point default_points[] = {
    {10 * 3600, {1e6 / NEUTRAL_KELVIN, 1.0}},
    {20 * 3600, {1e6 / 5500.0, 0.8}},
    {30 * 60, {1e6 / 4000.0, 0.7}},
};

static struct shade neutral(void) {
    return (struct shade){1e6 / NEUTRAL_KELVIN, 1.0};
}

static struct shade forced_warmth(void) {
    return (struct shade){1e6 / FORCED_KELVIN, 1.0};
}

static bool is_warm(struct shade s) {
    return s.mired > neutral().mired + 0.5 || s.brightness < 0.995;
}

static struct shade blend(struct shade a, struct shade b, double t) {
    return (struct shade){a.mired + (b.mired - a.mired) * t, a.brightness + (b.brightness - a.brightness) * t};
}

static bool barely_differs(struct shade a, struct shade b) {
    return fabs(a.mired - b.mired) < 12.0 && fabs(a.brightness - b.brightness) < 0.02;
}

static double smoothstep(double t) {
    return t * t * (3.0 - 2.0 * t);
}

static double ease_out_cubic(double t) {
    double u = 1.0 - t;
    return 1.0 - u * u * u;
}

static long long monotonic_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * NS_PER_SECOND + ts.tv_nsec;
}

static double clamp_unit(double v) {
    return v < 0.0 ? 0.0 : v > 1.0 ? 1.0 : v;
}

static void blackbody(double kelvin, double rgb[3]) {
    double t = kelvin / 100.0;
    if (t <= 66.0) {
        rgb[0] = 255.0;
        rgb[1] = 99.4708025861 * log(t) - 161.1195681661;
        rgb[2] = t <= 19.0 ? 0.0 : 138.5177312231 * log(t - 10.0) - 305.0447927307;
    } else {
        rgb[0] = 329.698727446 * pow(t - 60.0, -0.1332047592);
        rgb[1] = 288.1221695283 * pow(t - 60.0, -0.0755148492);
        rgb[2] = 255.0;
    }
    for (int i = 0; i < 3; i++)
        rgb[i] = clamp_unit(rgb[i] / 255.0);
}

static void channel_gains(struct shade s, double gains[3]) {
    double kelvin = 1e6 / s.mired;
    if (kelvin >= NEUTRAL_KELVIN) {
        gains[0] = gains[1] = gains[2] = s.brightness;
        return;
    }
    if (kelvin < WARMEST_KELVIN)
        kelvin = WARMEST_KELVIN;
    double warm[3], white[3];
    blackbody(kelvin, warm);
    blackbody(NEUTRAL_KELVIN, white);
    for (int i = 0; i < 3; i++)
        gains[i] = clamp_unit(warm[i] / white[i]) * s.brightness;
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
    channel_gains(n->shown, gains);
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

static void move_to(struct nightlight *n, struct shade target) {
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
        n->shown = blend(n->fade_from, n->fade_to, ease_out_cubic(progress));
    }
    send_shade(n);
}

static int second_of_day(time_t now) {
    struct tm local;
    localtime_r(&now, &local);
    return local.tm_hour * 3600 + local.tm_min * 60 + local.tm_sec;
}

static struct shade scheduled(const struct nightlight *n, time_t now, time_t *next_check) {
    if (n->point_count == 0) {
        *next_check = now + 3600;
        return neutral();
    }
    int today = second_of_day(now);
    int current = n->point_count - 1;
    for (int i = 0; i < n->point_count; i++)
        if (n->points[i].second_of_day <= today)
            current = i;
    int since = (today - n->points[current].second_of_day + DAY_SECONDS) % DAY_SECONDS;
    const struct point *previous = &n->points[(current + n->point_count - 1) % n->point_count];
    const struct point *upcoming = &n->points[(current + 1) % n->point_count];
    if (since < RAMP_SECONDS && n->point_count > 1) {
        *next_check = now + RAMP_STEP_SECONDS;
        return blend(previous->shade, n->points[current].shade, smoothstep((double)since / RAMP_SECONDS));
    }
    int until = (upcoming->second_of_day - today + DAY_SECONDS) % DAY_SECONDS;
    *next_check = now + (until == 0 ? DAY_SECONDS : until);
    return n->points[current].shade;
}

static int by_time(const void *a, const void *b) {
    return ((const struct point *)a)->second_of_day - ((const struct point *)b)->second_of_day;
}

static void load_schedule(struct nightlight *n) {
    FILE *f = fopen(n->config_path, "r");
    if (!f) {
        memcpy(n->points, default_points, sizeof default_points);
        n->point_count = sizeof default_points / sizeof *default_points;
    } else {
        n->point_count = 0;
        char line[256];
        int number = 0;
        while (fgets(line, sizeof line, f)) {
            number++;
            char *start = line + strspn(line, " \t");
            if (*start == '#' || *start == '\n' || *start == '\0')
                continue;
            int hour, minute;
            double kelvin, percent;
            if (sscanf(start, "%d:%d %lf %lf", &hour, &minute, &kelvin, &percent) != 4 || hour < 0 || hour > 23 ||
                minute < 0 || minute > 59 || kelvin < WARMEST_KELVIN || kelvin > NEUTRAL_KELVIN || percent < 10 ||
                percent > 100) {
                fprintf(stderr, "mars-nightlight: %s:%d: want \"HH:MM kelvin(1000-6500) brightness%%(10-100)\"\n",
                        n->config_path, number);
                continue;
            }
            if (n->point_count == MAX_POINTS)
                break;
            n->points[n->point_count++] = (struct point){hour * 3600 + minute * 60, {1e6 / kelvin, percent / 100.0}};
        }
        fclose(f);
    }
    qsort(n->points, n->point_count, sizeof *n->points, by_time);
}

static void write_flag(struct nightlight *n, bool on) {
    if (n->flag_on == on)
        return;
    n->flag_on = on;
    if (on) {
        FILE *f = fopen(n->flag_path, "w");
        if (f)
            fclose(f);
    } else {
        unlink(n->flag_path);
    }
}

static void save_override(const struct nightlight *n) {
    if (n->override == FOLLOW) {
        unlink(n->override_path);
        return;
    }
    char dir[sizeof n->override_path];
    snprintf(dir, sizeof dir, "%s", n->override_path);
    char *slash = strrchr(dir, '/');
    if (slash) {
        *slash = '\0';
        mkdir(dir, 0755);
    }
    char partial[sizeof n->override_path + 8];
    snprintf(partial, sizeof partial, "%s.new", n->override_path);
    FILE *f = fopen(partial, "w");
    if (!f)
        return;
    fprintf(f, "%s %d %lld\n", n->override == FORCE_ON ? "on" : "off", n->override_set_while_warm,
            (long long)n->override_set_at);
    if (fclose(f) == 0)
        rename(partial, n->override_path);
    else
        unlink(partial);
}

static void load_override(struct nightlight *n) {
    FILE *f = fopen(n->override_path, "r");
    if (!f)
        return;
    char word[4] = {0};
    int warm = 0;
    long long set_at = 0;
    bool kept = fscanf(f, "%3s %d %lld", word, &warm, &set_at) == 3 &&
                (strcmp(word, "on") == 0 || strcmp(word, "off") == 0);
    fclose(f);
    time_t now = time(NULL), ignored;
    kept = kept && set_at <= now && now - set_at < DAY_SECONDS;
    for (time_t t = set_at; kept && t <= now; t += 60)
        kept = is_warm(scheduled(n, t, &ignored)) == (warm != 0);
    if (!kept) {
        unlink(n->override_path);
        return;
    }
    n->override = strcmp(word, "on") == 0 ? FORCE_ON : FORCE_OFF;
    n->override_set_while_warm = warm != 0;
    n->override_set_at = set_at;
}

static struct shade wanted_now(struct nightlight *n, time_t *next_check) {
    struct shade planned = scheduled(n, time(NULL), next_check);
    if (n->override != FOLLOW && is_warm(planned) != n->override_set_while_warm) {
        n->override = FOLLOW;
        save_override(n);
    }
    switch (n->override) {
    case FORCE_OFF:
        return neutral();
    case FORCE_ON:
        return is_warm(planned) ? planned : forced_warmth();
    default:
        return planned;
    }
}

static void refresh(struct nightlight *n) {
    time_t next_check;
    struct shade target = wanted_now(n, &next_check);
    move_to(n, target);
    write_flag(n, is_warm(target));
    struct itimerspec at = {.it_value = {next_check, 0}};
    timerfd_settime(n->fds[FD_SCHEDULE].fd, TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET, &at, NULL);
}

static void set_wanted(struct nightlight *n, bool on) {
    time_t ignored;
    n->override = FOLLOW;
    bool planned_warm = is_warm(wanted_now(n, &ignored));
    if (planned_warm != on) {
        n->override = on ? FORCE_ON : FORCE_OFF;
        n->override_set_while_warm = planned_warm;
        n->override_set_at = time(NULL);
    }
    save_override(n);
    refresh(n);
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
    char word[32] = {0};
    ssize_t got = read(client, word, sizeof word - 1);
    if (got > 0) {
        word[strcspn(word, " \t\r\n")] = '\0';
        if (strcmp(word, "on") == 0)
            set_wanted(n, true);
        else if (strcmp(word, "off") == 0)
            set_wanted(n, false);
        else if (strcmp(word, "toggle") == 0)
            set_wanted(n, !n->flag_on);
        const char *reply = n->flag_on ? "on\n" : "off\n";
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
        if (info.ssi_signo == SIGHUP) {
            load_schedule(n);
            refresh(n);
        } else {
            n->quit = true;
        }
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
    for (int i = 0; i < FD_COUNT; i++) {
        if (n->fds[i].fd < 0) {
            fprintf(stderr, "mars-nightlight: setup failed: %s\n", strerror(errno));
            return 1;
        }
    }

    n->shown = neutral();
    n->must_send = true;
    n->flag_on = -1;
    load_schedule(n);
    load_override(n);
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
    }

    unlink(n->socket_path);
    unlink(n->flag_path);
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

static int run_command(struct nightlight *n, const char *word) {
    int fd = connect_to(n->socket_path);
    if (fd < 0) {
        fprintf(stderr, "mars-nightlight: not running (start it with --daemon)\n");
        return 1;
    }
    char line[32];
    int len = snprintf(line, sizeof line, "%s\n", word);
    char reply[16] = {0};
    bool ok = write(fd, line, len) == len && read(fd, reply, sizeof reply - 1) > 0;
    close(fd);
    if (!ok) {
        fprintf(stderr, "mars-nightlight: no answer\n");
        return 1;
    }
    fputs(reply, stdout);
    return 0;
}

static void usage(void) {
    fputs("usage: mars-nightlight --daemon | on | off | toggle | status\n", stderr);
}

int main(int argc, char **argv) {
    if (argc != 2) {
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
    snprintf(n.flag_path, sizeof n.flag_path, "%s/mars-nightlight-on", runtime);
    const char *instance = getenv("HYPRLAND_INSTANCE_SIGNATURE");
    if (instance && *instance)
        snprintf(n.hypr_socket, sizeof n.hypr_socket, "%s/hypr/%s/.socket.sock", runtime, instance);
    const char *config_home = getenv("XDG_CONFIG_HOME");
    if (config_home && *config_home)
        snprintf(n.config_path, sizeof n.config_path, "%s/mars/nightlight.conf", config_home);
    else
        snprintf(n.config_path, sizeof n.config_path, "%s/.config/mars/nightlight.conf", getenv("HOME"));
    const char *state_home = getenv("XDG_STATE_HOME");
    if (state_home && *state_home)
        snprintf(n.override_path, sizeof n.override_path, "%s/mars/nightlight-override", state_home);
    else
        snprintf(n.override_path, sizeof n.override_path, "%s/.local/state/mars/nightlight-override", getenv("HOME"));

    if (strcmp(argv[1], "--daemon") == 0)
        return run_daemon(&n);
    const char *words[] = {"on", "off", "toggle", "status"};
    for (size_t i = 0; i < sizeof words / sizeof *words; i++)
        if (strcmp(argv[1], words[i]) == 0)
            return run_command(&n, words[i]);
    usage();
    return 2;
}
