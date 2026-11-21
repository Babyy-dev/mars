#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/videodev2.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include "camera.h"

#define CLIENT_USAGE_EVENT (V4L2_EVENT_PRIVATE_START + 0x08E00000 + 1)
#define STOP_GRACE_MS 1500
#define RESTART_DELAY_MS 2000
#define BLACK_INTERVAL_MS 100
#define EXIT_RESTART_NOW 75
#define MOST_HOLDERS 8
#define SOURCE_NAME_SIZE 16

enum { POLL_DEVICE, POLL_SIGNALS, POLL_TIMER, POLL_READY, POLL_LISTENER, POLL_HOLDERS };

enum timer_purpose { TIMER_NONE, TIMER_STOP, TIMER_RESTART, TIMER_BLACK };

struct monitor {
	int device;
	int signals;
	int timer;
	int ready;
	int listener;
	int holders[MOST_HOLDERS];
	int holder_count;
	pid_t stream;
	bool stopping;
	struct timespec started;
	bool app_wanted;
	bool switched_off;
	bool streaming_frames;
	enum timer_purpose timer_purpose;
	char source[SOURCE_NAME_SIZE];
	char *black;
	size_t frame_size;
	char stream_path[4096];
	char runtime[4096];
};

static bool wanted(const struct monitor *m)
{
	return !m->switched_off && (m->app_wanted || m->holder_count > 0);
}

static void runtime_path(const struct monitor *m, const char *name, char *path, size_t size)
{
	snprintf(path, size, "%s/%s", m->runtime, name);
}

static void write_state(const struct monitor *m)
{
	char path[4200], temporary[4300];
	runtime_path(m, CAMERA_STATE_FILE, path, sizeof(path));
	snprintf(temporary, sizeof(temporary), "%s.new", path);
	FILE *file = fopen(temporary, "w");
	if (!file)
		return;
	bool on = m->stream > 0;
	fprintf(file, "on = %d\nstream = %d\nsource = %s\npreview = %d\nswitched_off = %d\n", on,
		on ? m->stream : 0, on && m->source[0] ? m->source : "none", m->holder_count > 0,
		m->switched_off);
	if (fclose(file) == 0)
		rename(temporary, path);
}

static bool find_loopback(char *path, size_t size)
{
	DIR *dir = opendir("/sys/devices/virtual/video4linux");
	if (!dir)
		return false;
	struct dirent *entry;
	bool found = false;
	while ((entry = readdir(dir))) {
		if (strncmp(entry->d_name, "video", 5) == 0) {
			snprintf(path, size, "/dev/%s", entry->d_name);
			found = true;
			break;
		}
	}
	closedir(dir);
	return found;
}

static int open_writer(const char *path, size_t *frame_size)
{
	int fd = open(path, O_RDWR | O_CLOEXEC);
	if (fd < 0)
		return -1;
	struct v4l2_format format = { .type = V4L2_BUF_TYPE_VIDEO_OUTPUT };
	format.fmt.pix.width = CAMERA_WIDTH;
	format.fmt.pix.height = CAMERA_HEIGHT;
	format.fmt.pix.pixelformat = V4L2_PIX_FMT_YUYV;
	format.fmt.pix.field = V4L2_FIELD_NONE;
	format.fmt.pix.bytesperline = CAMERA_WIDTH * 2;
	format.fmt.pix.sizeimage = CAMERA_WIDTH * CAMERA_HEIGHT * 2;
	format.fmt.pix.colorspace = V4L2_COLORSPACE_SRGB;
	if (ioctl(fd, VIDIOC_S_FMT, &format) < 0) {
		close(fd);
		return -1;
	}
	*frame_size = format.fmt.pix.sizeimage;
	struct v4l2_event_subscription subscription = {
		.type = CLIENT_USAGE_EVENT,
		.flags = V4L2_EVENT_SUB_FL_SEND_INITIAL,
	};
	if (ioctl(fd, VIDIOC_SUBSCRIBE_EVENT, &subscription) < 0) {
		close(fd);
		return -1;
	}
	return fd;
}

static int open_listener(const struct monitor *m)
{
	struct sockaddr_un address = { .sun_family = AF_UNIX };
	char path[4200];
	runtime_path(m, CAMERA_WANT_SOCKET, path, sizeof(path));
	if (strlen(path) >= sizeof(address.sun_path))
		return -1;
	strcpy(address.sun_path, path);
	unlink(path);
	int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
	if (fd < 0)
		return -1;
	if (bind(fd, (struct sockaddr *)&address, sizeof(address)) < 0 || listen(fd, MOST_HOLDERS) < 0) {
		close(fd);
		return -1;
	}
	return fd;
}

static char *black_frame(size_t size)
{
	char *frame = malloc(size);
	if (!frame)
		return NULL;
	for (size_t i = 0; i + 1 < size; i += 2) {
		frame[i] = 0x10;
		frame[i + 1] = (char)0x80;
	}
	return frame;
}

static void write_black(struct monitor *m)
{
	if (write(m->device, m->black, m->frame_size) < 0 && errno != EAGAIN)
		perror("mars-camera: black frame");
}

static void arm_timer(struct monitor *m, enum timer_purpose purpose, int first_ms, int interval_ms)
{
	struct itimerspec spec = {
		.it_value = { first_ms / 1000, (first_ms % 1000) * 1000000L },
		.it_interval = { interval_ms / 1000, (interval_ms % 1000) * 1000000L },
	};
	timerfd_settime(m->timer, 0, &spec, NULL);
	m->timer_purpose = purpose;
}

static void disarm_timer(struct monitor *m)
{
	struct itimerspec off = { 0 };
	timerfd_settime(m->timer, 0, &off, NULL);
	m->timer_purpose = TIMER_NONE;
}

static void hand_over(int fd, int target)
{
	if (fd == target)
		fcntl(fd, F_SETFD, 0);
	else
		dup2(fd, target);
}

static void start_stream(struct monitor *m)
{
	int ready_pipe[2];
	if (pipe2(ready_pipe, O_CLOEXEC) < 0) {
		perror("mars-camera: pipe");
		return;
	}
	pid_t pid = fork();
	if (pid < 0) {
		perror("mars-camera: fork");
		close(ready_pipe[0]);
		close(ready_pipe[1]);
		return;
	}
	if (pid == 0) {
		sigset_t none;
		sigemptyset(&none);
		sigprocmask(SIG_SETMASK, &none, NULL);
		hand_over(m->device, CAMERA_FRAMES_FD);
		hand_over(ready_pipe[1], CAMERA_READY_FD);
		execl(m->stream_path, "mars-camera-stream", (char *)NULL);
		perror("mars-camera: exec mars-camera-stream");
		_exit(127);
	}
	close(ready_pipe[1]);
	m->stream = pid;
	m->stopping = false;
	clock_gettime(CLOCK_MONOTONIC, &m->started);
	m->ready = ready_pipe[0];
	m->streaming_frames = false;
	m->source[0] = '\0';
	write_black(m);
	arm_timer(m, TIMER_BLACK, BLACK_INTERVAL_MS, BLACK_INTERVAL_MS);
	write_state(m);
	printf("mars-camera: camera on\n");
	fflush(stdout);
}

static void stop_stream(struct monitor *m)
{
	if (m->stream > 0 && kill(m->stream, SIGTERM) == 0)
		m->stopping = true;
}

static long ms_since(const struct timespec *then)
{
	struct timespec now;
	clock_gettime(CLOCK_MONOTONIC, &now);
	return (now.tv_sec - then->tv_sec) * 1000 + (now.tv_nsec - then->tv_nsec) / 1000000;
}

static void close_ready(struct monitor *m)
{
	if (m->ready >= 0) {
		close(m->ready);
		m->ready = -1;
	}
}

static void feed_black_while_switched_off(struct monitor *m)
{
	if (m->stream > 0)
		return;
	bool feeding = m->switched_off && m->app_wanted;
	if (feeding && m->timer_purpose != TIMER_BLACK) {
		write_black(m);
		arm_timer(m, TIMER_BLACK, BLACK_INTERVAL_MS, BLACK_INTERVAL_MS);
	} else if (!feeding && m->timer_purpose == TIMER_BLACK) {
		disarm_timer(m);
	}
}

static void follow_wanted(struct monitor *m)
{
	if (wanted(m)) {
		if (m->timer_purpose == TIMER_STOP)
			disarm_timer(m);
		if (m->stream <= 0 && m->timer_purpose != TIMER_RESTART)
			start_stream(m);
	} else if (m->stream > 0 && m->switched_off) {
		if (!m->stopping)
			stop_stream(m);
	} else if (m->stream > 0 && m->timer_purpose != TIMER_STOP) {
		arm_timer(m, TIMER_STOP, STOP_GRACE_MS, 0);
	}
	feed_black_while_switched_off(m);
}

static void read_switch(struct monitor *m)
{
	char path[4200];
	runtime_path(m, CAMERA_SWITCHED_OFF_FILE, path, sizeof(path));
	bool switched_off = access(path, F_OK) == 0;
	if (switched_off == m->switched_off)
		return;
	m->switched_off = switched_off;
	if (!switched_off && m->timer_purpose == TIMER_RESTART)
		disarm_timer(m);
	printf("mars-camera: switched %s\n", switched_off ? "off" : "back on");
	fflush(stdout);
	write_state(m);
	follow_wanted(m);
}

static void on_usage(struct monitor *m)
{
	struct v4l2_event event;
	do {
		if (ioctl(m->device, VIDIOC_DQEVENT, &event) < 0)
			return;
		if (event.type == CLIENT_USAGE_EVENT) {
			unsigned int count;
			memcpy(&count, &event.u, sizeof(count));
			m->app_wanted = count > 0;
		}
	} while (event.pending > 0);
	follow_wanted(m);
}

static void on_holder_arrived(struct monitor *m)
{
	int holder;
	while ((holder = accept4(m->listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK)) >= 0) {
		if (m->holder_count == MOST_HOLDERS) {
			close(holder);
			continue;
		}
		m->holders[m->holder_count++] = holder;
	}
	write_state(m);
	follow_wanted(m);
}

static void on_holder_event(struct monitor *m, int index)
{
	char discard[64];
	ssize_t got = read(m->holders[index], discard, sizeof(discard));
	if (got > 0 || (got < 0 && errno == EAGAIN))
		return;
	close(m->holders[index]);
	m->holders[index] = m->holders[--m->holder_count];
	write_state(m);
	follow_wanted(m);
}

static void on_ready(struct monitor *m)
{
	char said[SOURCE_NAME_SIZE] = { 0 };
	ssize_t got = read(m->ready, said, sizeof(said) - 1);
	if (got > 0) {
		said[strcspn(said, "\n")] = '\0';
		snprintf(m->source, sizeof(m->source), "%s", said);
		m->streaming_frames = true;
		if (m->timer_purpose == TIMER_BLACK)
			disarm_timer(m);
		write_state(m);
		printf("mars-camera: first frame after %ld ms (%s)\n", ms_since(&m->started), m->source);
		fflush(stdout);
	}
	close_ready(m);
}

static void on_timer(struct monitor *m)
{
	uint64_t expirations;
	if (read(m->timer, &expirations, sizeof(expirations)) < 0)
		return;
	switch (m->timer_purpose) {
	case TIMER_STOP:
		disarm_timer(m);
		stop_stream(m);
		break;
	case TIMER_RESTART:
		disarm_timer(m);
		if (wanted(m) && m->stream <= 0)
			start_stream(m);
		break;
	case TIMER_BLACK:
		if (!m->streaming_frames)
			write_black(m);
		break;
	case TIMER_NONE:
		break;
	}
}

static bool on_signal(struct monitor *m)
{
	struct signalfd_siginfo info;
	if (read(m->signals, &info, sizeof(info)) != sizeof(info))
		return true;
	if (info.ssi_signo == SIGUSR1) {
		read_switch(m);
		return true;
	}
	if (info.ssi_signo != SIGCHLD)
		return false;
	int status;
	pid_t pid;
	while ((pid = waitpid(-1, &status, WNOHANG)) > 0) {
		if (pid != m->stream)
			continue;
		bool stopped = m->stopping;
		m->stream = 0;
		m->stopping = false;
		m->streaming_frames = false;
		close_ready(m);
		if (m->timer_purpose == TIMER_BLACK || m->timer_purpose == TIMER_STOP)
			disarm_timer(m);
		write_state(m);
		printf("mars-camera: camera off\n");
		fflush(stdout);
		if (!wanted(m)) {
			feed_black_while_switched_off(m);
			continue;
		}
		write_black(m);
		bool now = stopped || (WIFEXITED(status) && WEXITSTATUS(status) == EXIT_RESTART_NOW);
		if (now)
			start_stream(m);
		else
			arm_timer(m, TIMER_RESTART, RESTART_DELAY_MS, 0);
	}
	return true;
}

static void stream_path(char *path, size_t size)
{
	char self[4000];
	ssize_t length = readlink("/proc/self/exe", self, sizeof(self) - 1);
	if (length < 0) {
		snprintf(path, size, "mars-camera-stream");
		return;
	}
	self[length] = '\0';
	char *slash = strrchr(self, '/');
	if (slash)
		*slash = '\0';
	snprintf(path, size, "%s/mars-camera-stream", self);
}

static bool make_runtime_dir(struct monitor *m)
{
	const char *base = getenv("XDG_RUNTIME_DIR");
	if (!base)
		return false;
	snprintf(m->runtime, sizeof(m->runtime), "%s/%s", base, CAMERA_RUNTIME_DIR);
	return mkdir(m->runtime, 0700) == 0 || errno == EEXIST;
}

int main(void)
{
	struct monitor m = { .ready = -1, .listener = -1, .timer_purpose = TIMER_NONE };
	char device_path[300];
	if (!find_loopback(device_path, sizeof(device_path))) {
		fprintf(stderr, "mars-camera: no v4l2loopback device\n");
		return 1;
	}
	m.device = open_writer(device_path, &m.frame_size);
	if (m.device < 0) {
		fprintf(stderr, "mars-camera: can't open %s for writing: %s\n", device_path, strerror(errno));
		return 1;
	}
	m.black = black_frame(m.frame_size);
	if (!m.black)
		return 1;
	write_black(&m);
	stream_path(m.stream_path, sizeof(m.stream_path));
	if (!make_runtime_dir(&m)) {
		fprintf(stderr, "mars-camera: no runtime directory\n");
		return 1;
	}
	m.listener = open_listener(&m);
	if (m.listener < 0)
		perror("mars-camera: the preview's socket");

	sigset_t mask;
	sigemptyset(&mask);
	sigaddset(&mask, SIGCHLD);
	sigaddset(&mask, SIGTERM);
	sigaddset(&mask, SIGINT);
	sigaddset(&mask, SIGUSR1);
	sigprocmask(SIG_BLOCK, &mask, NULL);
	m.signals = signalfd(-1, &mask, SFD_CLOEXEC);
	m.timer = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
	if (m.signals < 0 || m.timer < 0) {
		perror("mars-camera: setup");
		return 1;
	}
	write_state(&m);
	printf("mars-camera: watching %s\n", device_path);
	fflush(stdout);
	read_switch(&m);

	for (;;) {
		struct pollfd fds[POLL_HOLDERS + MOST_HOLDERS] = {
			[POLL_DEVICE] = { .fd = m.device, .events = POLLPRI },
			[POLL_SIGNALS] = { .fd = m.signals, .events = POLLIN },
			[POLL_TIMER] = { .fd = m.timer, .events = POLLIN },
			[POLL_READY] = { .fd = m.ready, .events = POLLIN },
			[POLL_LISTENER] = { .fd = m.listener, .events = POLLIN },
		};
		int holder_count = m.holder_count;
		for (int i = 0; i < holder_count; i++)
			fds[POLL_HOLDERS + i] = (struct pollfd){ .fd = m.holders[i], .events = POLLIN };
		if (poll(fds, POLL_HOLDERS + holder_count, -1) < 0) {
			if (errno == EINTR)
				continue;
			perror("mars-camera: poll");
			break;
		}
		if (fds[POLL_DEVICE].revents & POLLPRI)
			on_usage(&m);
		if (fds[POLL_READY].revents)
			on_ready(&m);
		if (fds[POLL_TIMER].revents & POLLIN)
			on_timer(&m);
		for (int i = holder_count - 1; i >= 0; i--)
			if (fds[POLL_HOLDERS + i].revents)
				on_holder_event(&m, i);
		if (fds[POLL_LISTENER].revents & POLLIN)
			on_holder_arrived(&m);
		if ((fds[POLL_SIGNALS].revents & POLLIN) && !on_signal(&m))
			break;
	}
	if (m.stream > 0) {
		kill(m.stream, SIGTERM);
		waitpid(m.stream, NULL, 0);
	}
	m.stream = 0;
	write_state(&m);
	return 0;
}
