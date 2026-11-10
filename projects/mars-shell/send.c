// mars-shell-send WORD...: hand one message to the running mars-shell, in about a
// millisecond (Python would take ~30 ms just to start).
//
// The words travel NUL-separated in one datagram to $XDG_RUNTIME_DIR/mars-shell.sock.
// Exit 0 once it's delivered; 1 when no mars-shell is listening, so the caller can start
// one (bin/mars-shell does); 2 on bad usage.
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 2) {
        fputs("usage: mars-shell-send WORD...\n", stderr);
        return 2;
    }
    char msg[4096];
    size_t len = 0;
    for (int i = 1; i < argc; i++) {
        size_t n = strlen(argv[i]);
        if (len + n + 1 > sizeof msg) {
            fputs("mars-shell-send: message too long\n", stderr);
            return 2;
        }
        memcpy(msg + len, argv[i], n);
        len += n;
        if (i < argc - 1)
            msg[len++] = '\0';
    }

    const char *dir = getenv("XDG_RUNTIME_DIR");
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    if (snprintf(addr.sun_path, sizeof addr.sun_path, "%s/mars-shell.sock", dir ? dir : "/tmp") >=
        (int)sizeof addr.sun_path)
        return 2;

    int fd = socket(AF_UNIX, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (fd < 0)
        return 1;
    ssize_t sent = sendto(fd, msg, len, 0, (struct sockaddr *)&addr, sizeof addr);
    int err = errno;
    close(fd);
    if (sent == (ssize_t)len)
        return 0;
    // ENOENT: never started; ECONNREFUSED: it died and left the socket file behind
    if (err != ENOENT && err != ECONNREFUSED)
        fprintf(stderr, "mars-shell-send: %s\n", strerror(err));
    return 1;
}
