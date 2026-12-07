#define _GNU_SOURCE
#include <poll.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#ifndef STOCK_HELPER
#define STOCK_HELPER "/usr/lib/gio-launch-desktop"
#endif

enum {
    ANSWER_WAIT_MS = 1000,
    LONGEST_ESCAPE = 6,
    LINE_HEAD = 16,
    MESSAGE_ROOM = 32768,
};

static const char *const ANSWERS[] = {"{\"t\":\"ok\"", "{\"t\":\"err\"", "{\"t\":\"bye\""};

static bool core_socket(struct sockaddr_un *address) {
    const char *core_dir = getenv("MARS_CORE_DIR");
    const char *runtime_dir = getenv("XDG_RUNTIME_DIR");
    int written;
    if (core_dir && *core_dir)
        written = snprintf(address->sun_path, sizeof address->sun_path, "%s/core.sock", core_dir);
    else if (runtime_dir && *runtime_dir)
        written = snprintf(address->sun_path, sizeof address->sun_path, "%s/mars/core.sock",
                           runtime_dir);
    else
        written = snprintf(address->sun_path, sizeof address->sun_path,
                           "/run/user/%u/mars/core.sock", getuid());
    return written > 0 && (size_t)written < sizeof address->sun_path;
}

static size_t json_string(char *out, size_t room, const char *text) {
    size_t length = 0;
    if (room < 3)
        return 0;
    out[length++] = '"';
    for (const unsigned char *at = (const unsigned char *)text; *at; at++) {
        if (length + LONGEST_ESCAPE + 1 >= room)
            return 0;
        if (*at == '"' || *at == '\\') {
            out[length++] = '\\';
            out[length++] = (char)*at;
        } else if (*at < 0x20) {
            length += (size_t)snprintf(out + length, room - length, "\\u%04x", *at);
        } else {
            out[length++] = (char)*at;
        }
    }
    out[length++] = '"';
    out[length] = '\0';
    return length;
}

static size_t adopt_request(char *out, size_t room, const char *desktop_file) {
    char quoted_file[MESSAGE_ROOM / 2];
    if (!json_string(quoted_file, sizeof quoted_file, desktop_file))
        return 0;
    int pid = (int)getpid();
    int written = snprintf(out, room,
                           "{\"t\":\"hello\",\"proto\":1,\"role\":\"ctl\",\"pid\":%d}\n"
                           "{\"t\":\"cmd\",\"id\":\"adopt\",\"do\":\"spawn.adopt\","
                           "\"args\":{\"pid\":%d,\"desktop_file\":%s}}\n",
                           pid, pid, quoted_file);
    return written > 0 && (size_t)written < room ? (size_t)written : 0;
}

static bool send_all(int core, const char *message, size_t length) {
    while (length > 0) {
        ssize_t sent = send(core, message, length, MSG_NOSIGNAL);
        if (sent <= 0)
            return false;
        message += sent;
        length -= (size_t)sent;
    }
    return true;
}

static long milliseconds_now(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

static bool is_answer(const char *head, size_t length) {
    for (size_t at = 0; at < sizeof ANSWERS / sizeof ANSWERS[0]; at++) {
        size_t answer_length = strlen(ANSWERS[at]);
        if (length >= answer_length && !memcmp(head, ANSWERS[at], answer_length))
            return true;
    }
    return false;
}

static void wait_for_answer(int core) {
    char chunk[4096];
    char head[LINE_HEAD];
    size_t head_length = 0;
    long deadline = milliseconds_now() + ANSWER_WAIT_MS;
    for (;;) {
        long left = deadline - milliseconds_now();
        struct pollfd readable = {.fd = core, .events = POLLIN};
        if (left <= 0 || poll(&readable, 1, (int)left) <= 0)
            return;
        ssize_t read_bytes = recv(core, chunk, sizeof chunk, 0);
        if (read_bytes <= 0)
            return;
        for (ssize_t at = 0; at < read_bytes; at++) {
            if (chunk[at] != '\n') {
                if (head_length < LINE_HEAD)
                    head[head_length++] = chunk[at];
                continue;
            }
            if (is_answer(head, head_length))
                return;
            head_length = 0;
        }
    }
}

static void ask_core_to_adopt(const char *desktop_file) {
    static char request[MESSAGE_ROOM];
    size_t length = adopt_request(request, sizeof request, desktop_file);
    struct sockaddr_un address = {.sun_family = AF_UNIX};
    if (!length || !core_socket(&address))
        return;
    int core = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (core < 0)
        return;
    if (connect(core, (struct sockaddr *)&address, sizeof address) == 0 &&
        send_all(core, request, length))
        wait_for_answer(core);
    close(core);
}

static int run_without_stock_helper(char **argv) {
    char pid_variable[64];
    snprintf(pid_variable, sizeof pid_variable, "%ld", (long)getpid());
    setenv("GIO_LAUNCHED_DESKTOP_FILE_PID", pid_variable, 1);
    execvp(argv[1], argv + 1);
    perror(argv[1]);
    return 1;
}

int main(int argc, char **argv) {
    if (argc < 2)
        return 1;
    const char *desktop_file = getenv("GIO_LAUNCHED_DESKTOP_FILE");
    if (desktop_file && desktop_file[0] == '/')
        ask_core_to_adopt(desktop_file);
    argv[0] = STOCK_HELPER;
    execv(STOCK_HELPER, argv);
    return run_without_stock_helper(argv);
}
