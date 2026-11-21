#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/videodev2.h>
#include <poll.h>
#include <signal.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include "camera.h"

#define CLIENT_USAGE_EVENT (V4L2_EVENT_PRIVATE_START + 0x08E00000 + 1)
#define STOP_GRACE_MS 1500
#define RESTART_DELAY_MS 2000
#define BLACK_INTERVAL_MS 100
#define HOLD_INTERVAL_MS 33
#define FIRST_FRAME_WAIT_MS 3000
#define FEED_STALL_MS 2000
#define KEYFRAME_ASK_MS 1000
#define EXIT_RESTART_NOW 75
#define MOST_HOLDERS 8
#define MOST_OFFERS 8
#define KEY_SIZE 128
#define OFFER_SIZE 512
#define ENGINE_SIZE 16
#define SAID_SIZE 128
#define FEED_LENGTH_SIZE 4
#define FEED_INBOX_START (64 << 10)
#define MOST_FEED_MESSAGE (16 << 20)
#define FEED_PIPE_SIZE (1 << 20)
#define STATE_LINE_SIZE 8192
#define HANDED_FDS 5

enum kind { LAPTOP, REMOTE, KINDS };

enum remote_state { REMOTE_OFF, REMOTE_WAITING, REMOTE_LIVE, REMOTE_STALLED, REMOTE_RESUMING };

enum feed_type { FEED_OFFER = 1, FEED_GONE, FEED_USE, FEED_FRAME, FEED_WANT, FEED_KEYFRAME, FEED_STATE };

enum {
	POLL_DEVICE,
	POLL_SIGNALS,
	POLL_GRACE,
	POLL_RESTART,
	POLL_FILL,
	POLL_STALL,
	POLL_LISTENER,
	POLL_FEED_LISTENER,
	POLL_FEED,
	POLL_SAID,
	POLL_REMOTE_FEED = POLL_SAID + KINDS,
	POLL_HOLDERS,
};

struct writer {
	pid_t pid;
	int said;
	int gate;
	int feed;
	char line[SAID_SIZE];
	size_t line_length;
	bool ready;
	bool announced;
	bool open;
	bool closing;
	bool stopping;
	bool leaving;
	bool resting;
	bool needs_keyframe;
	struct timespec started;
	struct timespec keyframe_asked;
	char engine[ENGINE_SIZE];
	char key[KEY_SIZE];
	char *unsent;
	size_t unsent_length;
	size_t unsent_done;
};

struct offer {
	char key[KEY_SIZE];
	char text[OFFER_SIZE];
};

struct monitor {
	int device;
	int signals;
	int grace;
	int restart;
	int fill;
	int stall;
	int listener;
	int feed_listener;
	int feed;
	int holders[MOST_HOLDERS];
	int holder_count;
	struct writer writers[KINDS];
	int shown;
	struct timespec switching;
	bool app_wanted;
	bool switched_off;
	bool grace_armed;
	int fill_interval;
	enum remote_state remote;
	bool want_on;
	char wanted_key[KEY_SIZE];
	char chosen[KEY_SIZE];
	struct offer offers[MOST_OFFERS];
	int offer_count;
	int held;
	char *held_frame;
	bool held_valid;
	char *black;
	size_t frame_size;
	char *inbox;
	size_t inbox_length;
	size_t inbox_size;
	bool state_told;
	char state_sent[2 * KEY_SIZE + 2];
	char stream_path[4096];
	char runtime[4096];
};

static const char *const kind_names[KINDS] = { [LAPTOP] = "laptop", [REMOTE] = "remote" };

static void reconcile(struct monitor *m);

static void say(const char *format, ...) __attribute__((format(printf, 1, 2)));

static void say(const char *format, ...)
{
	va_list arguments;
	va_start(arguments, format);
	fputs("mars-camera: ", stdout);
	vprintf(format, arguments);
	putchar('\n');
	fflush(stdout);
	va_end(arguments);
}

static long ms_since(const struct timespec *then)
{
	struct timespec now;
	clock_gettime(CLOCK_MONOTONIC, &now);
	return (now.tv_sec - then->tv_sec) * 1000 + (now.tv_nsec - then->tv_nsec) / 1000000;
}

static void set_timer(int fd, int first_ms, int interval_ms)
{
	struct itimerspec spec = {
		.it_value = { first_ms / 1000, (first_ms % 1000) * 1000000L },
		.it_interval = { interval_ms / 1000, (interval_ms % 1000) * 1000000L },
	};
	timerfd_settime(fd, 0, &spec, NULL);
}

static bool drain_timer(int fd)
{
	uint64_t expirations;
	return read(fd, &expirations, sizeof(expirations)) == sizeof(expirations);
}

static bool wanted(const struct monitor *m)
{
	return !m->switched_off && (m->app_wanted || m->holder_count > 0);
}

static int offer_index(const struct monitor *m, const char *key)
{
	for (int i = 0; i < m->offer_count; i++)
		if (strcmp(m->offers[i].key, key) == 0)
			return i;
	return -1;
}

static bool remote_wanted(const struct monitor *m)
{
	return wanted(m) && m->chosen[0] && offer_index(m, m->chosen) >= 0;
}

static enum kind target(const struct monitor *m)
{
	bool remote_first = m->remote == REMOTE_WAITING || m->remote == REMOTE_LIVE;
	return remote_wanted(m) && remote_first ? REMOTE : LAPTOP;
}

static void runtime_path(const struct monitor *m, const char *name, char *path, size_t size)
{
	snprintf(path, size, "%s/%s", m->runtime, name);
}

static const char *showing(const struct monitor *m)
{
	return m->shown == REMOTE ? m->writers[REMOTE].key : "";
}

static void write_state(const struct monitor *m)
{
	char path[4200], temporary[4300];
	runtime_path(m, CAMERA_STATE_FILE, path, sizeof(path));
	snprintf(temporary, sizeof(temporary), "%s.new", path);
	FILE *file = fopen(temporary, "w");
	if (!file)
		return;
	const struct writer *shown = m->shown >= 0 ? &m->writers[m->shown] : NULL;
	pid_t stream = shown ? shown->pid : m->writers[LAPTOP].pid > 0 ? m->writers[LAPTOP].pid : m->writers[REMOTE].pid;
	bool on = stream > 0;
	fprintf(file, "on = %d\nstream = %d\nengine = %s\nsource = %s\nshowing = %s\noffers = ", on, on ? stream : 0,
		shown && shown->engine[0] ? shown->engine : "none", m->chosen, showing(m));
	for (int i = 0; i < m->offer_count; i++)
		fprintf(file, "%s%s", i ? "," : "", m->offers[i].key);
	fprintf(file, "\npreview = %d\nswitched_off = %d\n", m->holder_count > 0, m->switched_off);
	if (fclose(file) == 0)
		rename(temporary, path);
}

static void read_chosen(struct monitor *m)
{
	char path[4200], line[STATE_LINE_SIZE], chosen[KEY_SIZE] = "";
	runtime_path(m, CAMERA_STATE_FILE, path, sizeof(path));
	FILE *file = fopen(path, "r");
	if (!file)
		return;
	bool current_layout = false;
	while (fgets(line, sizeof(line), file)) {
		line[strcspn(line, "\n")] = '\0';
		if (strncmp(line, "engine = ", 9) == 0)
			current_layout = true;
		if (strncmp(line, "source = ", 9) == 0)
			snprintf(chosen, sizeof(chosen), "%.*s", (int)sizeof(chosen) - 1, line + 9);
	}
	fclose(file);
	if (current_layout)
		snprintf(m->chosen, sizeof(m->chosen), "%s", chosen);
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
	format.fmt.pix.sizeimage = CAMERA_FRAME_SIZE;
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

static int open_listener(const struct monitor *m, const char *name, int backlog)
{
	struct sockaddr_un address = { .sun_family = AF_UNIX };
	char path[4200];
	runtime_path(m, name, path, sizeof(path));
	if (strlen(path) >= sizeof(address.sun_path))
		return -1;
	strcpy(address.sun_path, path);
	unlink(path);
	int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
	if (fd < 0)
		return -1;
	if (bind(fd, (struct sockaddr *)&address, sizeof(address)) < 0 || listen(fd, backlog) < 0) {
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

static bool make_held(struct monitor *m)
{
	m->held = memfd_create("mars-camera-held", MFD_CLOEXEC);
	if (m->held < 0 || ftruncate(m->held, (off_t)m->frame_size) < 0)
		return false;
	m->held_frame = mmap(NULL, m->frame_size, PROT_READ, MAP_SHARED, m->held, 0);
	return m->held_frame != MAP_FAILED;
}

static void forget_held(struct monitor *m)
{
	if (!m->held_valid)
		return;
	m->held_valid = false;
	if (ftruncate(m->held, 0) < 0 || ftruncate(m->held, (off_t)m->frame_size) < 0)
		perror("mars-camera: held frame");
}

static void write_fill(struct monitor *m)
{
	const char *frame = m->held_valid && !m->switched_off ? m->held_frame : m->black;
	if (write(m->device, frame, m->frame_size) < 0 && errno != EAGAIN)
		perror("mars-camera: fill frame");
}

static void update_fill(struct monitor *m)
{
	int interval = 0;
	if (m->switched_off && m->app_wanted)
		interval = BLACK_INTERVAL_MS;
	else if (wanted(m) && m->shown < 0)
		interval = m->held_valid ? HOLD_INTERVAL_MS : BLACK_INTERVAL_MS;
	if (interval == m->fill_interval)
		return;
	m->fill_interval = interval;
	if (interval)
		write_fill(m);
	set_timer(m->fill, interval, interval);
}

static void send_feed(struct monitor *m, enum feed_type type, const void *payload, size_t length)
{
	if (m->feed < 0)
		return;
	uint32_t size = (uint32_t)length + 1;
	uint8_t header[FEED_LENGTH_SIZE + 1] = { size, size >> 8, size >> 16, size >> 24, type };
	struct iovec parts[] = { { header, sizeof(header) }, { (void *)payload, length } };
	struct msghdr message = { .msg_iov = parts, .msg_iovlen = 2 };
	ssize_t sent = sendmsg(m->feed, &message, MSG_NOSIGNAL | MSG_DONTWAIT);
	if (sent >= 0 && (size_t)sent != sizeof(header) + length)
		say("feed: a message went out cut short");
}

static void send_want(struct monitor *m, bool on, const char *key)
{
	char payload[KEY_SIZE + 1];
	payload[0] = on;
	size_t length = strlen(key);
	memcpy(payload + 1, key, length);
	send_feed(m, FEED_WANT, payload, length + 1);
}

static void send_state(struct monitor *m)
{
	char state[sizeof(m->state_sent)];
	snprintf(state, sizeof(state), "%s\t%s", m->chosen, showing(m));
	if (m->state_told && strcmp(state, m->state_sent) == 0)
		return;
	snprintf(m->state_sent, sizeof(m->state_sent), "%s", state);
	m->state_told = m->feed >= 0;
	send_feed(m, FEED_STATE, state, strlen(state));
}

static void ask_keyframe(struct monitor *m)
{
	struct writer *w = &m->writers[REMOTE];
	if (!m->want_on || (w->keyframe_asked.tv_sec && ms_since(&w->keyframe_asked) < KEYFRAME_ASK_MS))
		return;
	clock_gettime(CLOCK_MONOTONIC, &w->keyframe_asked);
	send_feed(m, FEED_KEYFRAME, m->wanted_key, strlen(m->wanted_key));
}

static void hand_over_fds(const int *sources, int count)
{
	int moved[HANDED_FDS];
	for (int i = 0; i < count; i++)
		moved[i] = sources[i] < 0 ? -1 : fcntl(sources[i], F_DUPFD_CLOEXEC, 64);
	for (int i = 0; i < count; i++)
		if (moved[i] >= 0)
			dup2(moved[i], CAMERA_FRAMES_FD + i);
}

static void start_writer(struct monitor *m, enum kind kind)
{
	struct writer *w = &m->writers[kind];
	int said[2], gate[2], feed[2] = { -1, -1 };
	if (pipe2(said, O_CLOEXEC) < 0)
		return;
	if (pipe2(gate, O_CLOEXEC) < 0) {
		close(said[0]);
		close(said[1]);
		return;
	}
	if (kind == REMOTE && pipe2(feed, O_CLOEXEC) < 0) {
		perror("mars-camera: pipe");
		close(said[0]);
		close(said[1]);
		close(gate[0]);
		close(gate[1]);
		return;
	}
	pid_t pid = fork();
	if (pid < 0) {
		perror("mars-camera: fork");
		int ends[] = { said[0], said[1], gate[0], gate[1], feed[0], feed[1] };
		for (size_t i = 0; i < sizeof(ends) / sizeof(*ends); i++)
			if (ends[i] >= 0)
				close(ends[i]);
		return;
	}
	if (pid == 0) {
		sigset_t none;
		sigemptyset(&none);
		sigprocmask(SIG_SETMASK, &none, NULL);
		signal(SIGPIPE, SIG_DFL);
		int fds[] = { m->device, said[1], gate[0], m->held, feed[0] };
		hand_over_fds(fds, kind == REMOTE ? HANDED_FDS : HANDED_FDS - 1);
		if (kind == REMOTE)
			execl(m->stream_path, "mars-camera-stream", CAMERA_REMOTE_FLAG, (char *)NULL);
		else
			execl(m->stream_path, "mars-camera-stream", (char *)NULL);
		perror("mars-camera: exec mars-camera-stream");
		_exit(127);
	}
	close(said[1]);
	close(gate[0]);
	*w = (struct writer){ .pid = pid, .said = said[0], .gate = gate[1], .feed = feed[1] };
	fcntl(w->said, F_SETFL, O_NONBLOCK);
	if (kind == REMOTE) {
		close(feed[0]);
		fcntl(w->feed, F_SETFL, O_NONBLOCK);
		fcntl(w->feed, F_SETPIPE_SZ, FEED_PIPE_SIZE);
		snprintf(w->key, sizeof(w->key), "%s", m->wanted_key);
		w->needs_keyframe = true;
		ask_keyframe(m);
	}
	clock_gettime(CLOCK_MONOTONIC, &w->started);
	say("%s stream started (%d)", kind_names[kind], pid);
}

static void stop_writer(struct monitor *m, enum kind kind)
{
	struct writer *w = &m->writers[kind];
	if (w->pid <= 0 || w->stopping)
		return;
	if (kill(w->pid, SIGTERM) == 0) {
		w->stopping = true;
		w->closing = w->open;
		if (w->open)
			clock_gettime(CLOCK_MONOTONIC, &m->switching);
	}
}

static void close_writer(struct monitor *m, enum kind kind, bool keep)
{
	struct writer *w = &m->writers[kind];
	if (!keep) {
		stop_writer(m, kind);
		return;
	}
	char close_gate = CAMERA_GATE_CLOSE;
	if (write(w->gate, &close_gate, 1) != 1)
		return;
	w->closing = true;
	w->ready = false;
	clock_gettime(CLOCK_MONOTONIC, &m->switching);
}

static void open_gate(struct monitor *m, enum kind kind)
{
	struct writer *w = &m->writers[kind];
	char open = CAMERA_GATE_OPEN;
	if (write(w->gate, &open, 1) != 1)
		return;
	bool switched = m->switching.tv_sec != 0;
	w->open = true;
	m->shown = kind;
	if (switched)
		say("showing %s (%s) %ld ms after the old one let go", kind_names[kind], w->engine, ms_since(&m->switching));
	else
		say("showing %s (%s)", kind_names[kind], w->engine);
	m->switching = (struct timespec){ 0 };
}

static void writer_closed(struct monitor *m, enum kind kind, bool held)
{
	struct writer *w = &m->writers[kind];
	w->open = false;
	w->closing = false;
	if (m->shown == (int)kind)
		m->shown = -1;
	if (held)
		m->held_valid = true;
}

static void clear_writer(struct writer *w)
{
	if (w->said >= 0)
		close(w->said);
	if (w->gate >= 0)
		close(w->gate);
	if (w->feed >= 0)
		close(w->feed);
	free(w->unsent);
	*w = (struct writer){ .said = -1, .gate = -1, .feed = -1 };
}

static void update_want(struct monitor *m)
{
	bool on = remote_wanted(m);
	bool still_showing = m->shown == REMOTE && wanted(m) && offer_index(m, m->wanted_key) >= 0;
	if (on == m->want_on && (!on || strcmp(m->wanted_key, m->chosen) == 0))
		return;
	if (!on && m->want_on && still_showing)
		return;
	if (m->want_on) {
		send_want(m, false, m->wanted_key);
		m->want_on = false;
		m->remote = REMOTE_OFF;
		set_timer(m->stall, 0, 0);
	}
	if (!on)
		return;
	snprintf(m->wanted_key, sizeof(m->wanted_key), "%s", m->chosen);
	send_want(m, true, m->wanted_key);
	m->want_on = true;
	m->remote = REMOTE_WAITING;
	set_timer(m->stall, FIRST_FRAME_WAIT_MS, 0);
	struct writer *w = &m->writers[REMOTE];
	if (w->pid > 0 && strcmp(w->key, m->wanted_key) != 0)
		stop_writer(m, REMOTE);
}

static bool anything_running(const struct monitor *m)
{
	return m->writers[LAPTOP].pid > 0 || m->writers[REMOTE].pid > 0;
}

static void reconcile(struct monitor *m)
{
	update_want(m);
	if (!wanted(m)) {
		if (m->switched_off) {
			stop_writer(m, LAPTOP);
			stop_writer(m, REMOTE);
		} else if (anything_running(m) && !m->grace_armed) {
			set_timer(m->grace, STOP_GRACE_MS, 0);
			m->grace_armed = true;
		}
		if (!anything_running(m))
			forget_held(m);
	} else {
		if (m->grace_armed) {
			set_timer(m->grace, 0, 0);
			m->grace_armed = false;
		}
		enum kind next = target(m);
		bool run[KINDS] = {
			[LAPTOP] = next == LAPTOP || m->shown == LAPTOP,
			[REMOTE] = remote_wanted(m) || m->shown == REMOTE,
		};
		for (int k = 0; k < KINDS; k++) {
			struct writer *w = &m->writers[k];
			if (run[k] && w->pid <= 0 && !w->resting)
				start_writer(m, k);
			else if (!run[k] && w->pid > 0)
				stop_writer(m, k);
		}
		bool closing = m->writers[LAPTOP].closing || m->writers[REMOTE].closing;
		struct writer *w = &m->writers[next];
		if (m->shown != (int)next && w->ready && !w->stopping && !w->leaving && !closing) {
			if (m->shown < 0)
				open_gate(m, next);
			else
				close_writer(m, m->shown, m->shown == REMOTE && remote_wanted(m));
		}
	}
	update_fill(m);
	write_state(m);
	send_state(m);
}

static void on_said_line(struct monitor *m, enum kind kind, const char *line)
{
	struct writer *w = &m->writers[kind];
	size_t ready_length = strlen(CAMERA_SAID_READY);
	if (strncmp(line, CAMERA_SAID_READY, ready_length) == 0) {
		snprintf(w->engine, sizeof(w->engine), "%s", line[ready_length] ? line + ready_length + 1 : "");
		w->ready = true;
		if (!w->announced) {
			w->announced = true;
			say("%s: first frame after %ld ms (%s)", kind_names[kind], ms_since(&w->started), w->engine);
		}
		if (kind == REMOTE && (m->remote == REMOTE_WAITING || m->remote == REMOTE_RESUMING)) {
			m->remote = REMOTE_LIVE;
			set_timer(m->stall, FEED_STALL_MS, 0);
			say("%s is live", w->key);
		}
	} else if (strcmp(line, CAMERA_SAID_HELD) == 0 || strcmp(line, CAMERA_SAID_SHUT) == 0) {
		w->leaving = !w->closing;
		w->ready = false;
		if (w->open)
			writer_closed(m, kind, strcmp(line, CAMERA_SAID_HELD) == 0);
	}
}

static void on_said(struct monitor *m, enum kind kind)
{
	struct writer *w = &m->writers[kind];
	char chunk[512];
	ssize_t got;
	while ((got = read(w->said, chunk, sizeof(chunk))) > 0) {
		for (ssize_t i = 0; i < got; i++) {
			if (chunk[i] != '\n') {
				if (w->line_length + 1 < sizeof(w->line))
					w->line[w->line_length++] = chunk[i];
				continue;
			}
			w->line[w->line_length] = '\0';
			w->line_length = 0;
			on_said_line(m, kind, w->line);
		}
	}
	if (got == 0) {
		close(w->said);
		w->said = -1;
	}
	reconcile(m);
}

static void on_writer_exit(struct monitor *m, enum kind kind, int status)
{
	struct writer *w = &m->writers[kind];
	bool stopped = w->stopping;
	if (w->open)
		writer_closed(m, kind, false);
	clear_writer(w);
	say("%s stream ended", kind_names[kind]);
	bool restart_now = stopped || (WIFEXITED(status) && WEXITSTATUS(status) == EXIT_RESTART_NOW);
	if (restart_now)
		return;
	w->resting = true;
	set_timer(m->restart, RESTART_DELAY_MS, 0);
	if (kind == REMOTE && m->remote != REMOTE_OFF && m->remote != REMOTE_STALLED) {
		m->remote = REMOTE_STALLED;
		say("%s: its stream failed, the laptop camera stands in", m->wanted_key);
	}
}

static void flush_unsent(struct writer *w)
{
	while (w->unsent_done < w->unsent_length) {
		ssize_t sent = write(w->feed, w->unsent + w->unsent_done, w->unsent_length - w->unsent_done);
		if (sent <= 0)
			return;
		w->unsent_done += (size_t)sent;
	}
	w->unsent_length = w->unsent_done = 0;
}

static void forward_unit(struct monitor *m, const uint8_t *payload, size_t length)
{
	struct writer *w = &m->writers[REMOTE];
	if (w->pid <= 0 || w->feed < 0)
		return;
	bool keyframe = payload[0] & CAMERA_KEYFRAME_BIT;
	if (w->unsent_done < w->unsent_length)
		w->needs_keyframe = true;
	if (w->needs_keyframe && (!keyframe || w->unsent_done < w->unsent_length)) {
		ask_keyframe(m);
		return;
	}
	w->needs_keyframe = false;
	uint32_t size = (uint32_t)length;
	uint8_t header[FEED_LENGTH_SIZE] = { size, size >> 8, size >> 16, size >> 24 };
	struct iovec parts[] = { { header, sizeof(header) }, { (void *)payload, length } };
	ssize_t sent = writev(w->feed, parts, 2);
	size_t total = sizeof(header) + length;
	if (sent < 0) {
		w->needs_keyframe = true;
		return;
	}
	if ((size_t)sent == total)
		return;
	char *unsent = realloc(w->unsent, total);
	if (!unsent) {
		w->needs_keyframe = true;
		return;
	}
	w->unsent = unsent;
	memcpy(unsent, header, sizeof(header));
	memcpy(unsent + sizeof(header), payload, length);
	w->unsent_length = total;
	w->unsent_done = (size_t)sent;
}

static void on_unit(struct monitor *m, const uint8_t *payload, size_t length)
{
	if (!m->want_on || length < CAMERA_AU_HEADER_SIZE)
		return;
	if (m->remote == REMOTE_LIVE)
		set_timer(m->stall, FEED_STALL_MS, 0);
	if (m->remote == REMOTE_STALLED) {
		m->remote = REMOTE_RESUMING;
		m->writers[REMOTE].needs_keyframe = true;
		say("%s: frames again", m->wanted_key);
	}
	forward_unit(m, payload, length);
}

static void on_offer(struct monitor *m, const char *text, size_t length)
{
	struct offer offer;
	snprintf(offer.text, sizeof(offer.text), "%.*s", (int)length, text);
	snprintf(offer.key, sizeof(offer.key), "%.*s", (int)strcspn(offer.text, "\t"), offer.text);
	if (!offer.key[0])
		return;
	int index = offer_index(m, offer.key);
	if (index < 0) {
		if (m->offer_count == MOST_OFFERS)
			return;
		index = m->offer_count++;
	}
	m->offers[index] = offer;
	say("offered: %s", offer.text);
}

static void on_gone(struct monitor *m, const char *key, size_t length)
{
	char gone[KEY_SIZE];
	snprintf(gone, sizeof(gone), "%.*s", (int)length, key);
	int index = offer_index(m, gone);
	if (index < 0)
		return;
	m->offers[index] = m->offers[--m->offer_count];
	say("gone: %s", gone);
}

static void on_use(struct monitor *m, const char *key, size_t length)
{
	char chosen[KEY_SIZE];
	snprintf(chosen, sizeof(chosen), "%.*s", (int)length, key);
	if (strcmp(chosen, m->chosen) == 0)
		return;
	snprintf(m->chosen, sizeof(m->chosen), "%s", chosen);
	say("source: %s", chosen[0] ? chosen : "the laptop camera");
}

static void on_feed_message(struct monitor *m, uint8_t type, const uint8_t *payload, size_t length)
{
	switch (type) {
	case FEED_OFFER:
		on_offer(m, (const char *)payload, length);
		break;
	case FEED_GONE:
		on_gone(m, (const char *)payload, length);
		break;
	case FEED_USE:
		on_use(m, (const char *)payload, length);
		break;
	case FEED_FRAME:
		on_unit(m, payload, length);
		return;
	default:
		return;
	}
	reconcile(m);
}

static void drop_feed(struct monitor *m)
{
	if (m->feed < 0)
		return;
	close(m->feed);
	m->feed = -1;
	m->offer_count = 0;
	m->want_on = false;
	m->remote = REMOTE_OFF;
	m->state_told = false;
	m->inbox_length = 0;
	set_timer(m->stall, 0, 0);
	say("feed: the link daemon left");
	reconcile(m);
}

static void on_feed_arrived(struct monitor *m)
{
	int fd = accept4(m->feed_listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
	if (fd < 0)
		return;
	drop_feed(m);
	m->feed = fd;
	say("feed: the link daemon is here");
	send_state(m);
}

static bool make_room(struct monitor *m, size_t size)
{
	if (size <= m->inbox_size)
		return true;
	char *inbox = realloc(m->inbox, size);
	if (!inbox)
		return false;
	m->inbox = inbox;
	m->inbox_size = size;
	return true;
}

static void on_feed(struct monitor *m)
{
	for (;;) {
		size_t wanted_size = m->inbox_size ? m->inbox_size : FEED_INBOX_START;
		if (m->inbox_length >= FEED_LENGTH_SIZE) {
			const uint8_t *head = (const uint8_t *)m->inbox;
			size_t length = head[0] | head[1] << 8 | head[2] << 16 | (size_t)head[3] << 24;
			if (length == 0 || length > MOST_FEED_MESSAGE) {
				drop_feed(m);
				return;
			}
			if (FEED_LENGTH_SIZE + length > wanted_size)
				wanted_size = FEED_LENGTH_SIZE + length;
		}
		if (!make_room(m, wanted_size)) {
			drop_feed(m);
			return;
		}
		ssize_t got = recv(m->feed, m->inbox + m->inbox_length, m->inbox_size - m->inbox_length, MSG_DONTWAIT);
		if (got == 0 || (got < 0 && errno != EAGAIN && errno != EINTR)) {
			drop_feed(m);
			return;
		}
		if (got < 0)
			return;
		m->inbox_length += (size_t)got;
		size_t used = 0;
		while (m->inbox_length - used >= FEED_LENGTH_SIZE) {
			const uint8_t *head = (const uint8_t *)m->inbox + used;
			size_t length = head[0] | head[1] << 8 | head[2] << 16 | (size_t)head[3] << 24;
			if (length == 0 || length > MOST_FEED_MESSAGE) {
				drop_feed(m);
				return;
			}
			if (m->inbox_length - used < FEED_LENGTH_SIZE + length)
				break;
			on_feed_message(m, head[FEED_LENGTH_SIZE], head + FEED_LENGTH_SIZE + 1, length - 1);
			if (m->feed < 0)
				return;
			used += FEED_LENGTH_SIZE + length;
		}
		memmove(m->inbox, m->inbox + used, m->inbox_length - used);
		m->inbox_length -= used;
	}
}

static void on_stall(struct monitor *m)
{
	if (!drain_timer(m->stall))
		return;
	if (m->remote != REMOTE_WAITING && m->remote != REMOTE_LIVE)
		return;
	say("%s: no frames for %d ms, the laptop camera stands in", m->wanted_key,
	    m->remote == REMOTE_WAITING ? FIRST_FRAME_WAIT_MS : FEED_STALL_MS);
	m->remote = REMOTE_STALLED;
	reconcile(m);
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
	reconcile(m);
}

static void read_switch(struct monitor *m)
{
	char path[4200];
	runtime_path(m, CAMERA_SWITCHED_OFF_FILE, path, sizeof(path));
	bool switched_off = access(path, F_OK) == 0;
	if (switched_off == m->switched_off)
		return;
	m->switched_off = switched_off;
	if (!switched_off) {
		forget_held(m);
		m->writers[LAPTOP].resting = false;
		m->writers[REMOTE].resting = false;
	}
	say("switched %s", switched_off ? "off" : "back on");
	reconcile(m);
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
	reconcile(m);
}

static void on_holder_event(struct monitor *m, int index)
{
	char discard[64];
	ssize_t got = read(m->holders[index], discard, sizeof(discard));
	if (got > 0 || (got < 0 && errno == EAGAIN))
		return;
	close(m->holders[index]);
	m->holders[index] = m->holders[--m->holder_count];
	reconcile(m);
}

static void on_grace(struct monitor *m)
{
	if (!drain_timer(m->grace))
		return;
	m->grace_armed = false;
	stop_writer(m, LAPTOP);
	stop_writer(m, REMOTE);
	reconcile(m);
}

static void on_restart(struct monitor *m)
{
	if (!drain_timer(m->restart))
		return;
	m->writers[LAPTOP].resting = false;
	m->writers[REMOTE].resting = false;
	reconcile(m);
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
	while ((pid = waitpid(-1, &status, WNOHANG)) > 0)
		for (int k = 0; k < KINDS; k++)
			if (m->writers[k].pid == pid)
				on_writer_exit(m, k, status);
	reconcile(m);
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

static void stop_all(struct monitor *m)
{
	for (int k = 0; k < KINDS; k++) {
		if (m->writers[k].pid <= 0)
			continue;
		kill(m->writers[k].pid, SIGTERM);
		waitpid(m->writers[k].pid, NULL, 0);
		clear_writer(&m->writers[k]);
	}
	m->shown = -1;
}

int main(void)
{
	struct monitor m = { .listener = -1, .feed_listener = -1, .feed = -1, .shown = -1, .held = -1 };
	for (int k = 0; k < KINDS; k++)
		clear_writer(&m.writers[k]);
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
	if (!m.black || !make_held(&m)) {
		perror("mars-camera: frames");
		return 1;
	}
	write_fill(&m);
	stream_path(m.stream_path, sizeof(m.stream_path));
	if (!make_runtime_dir(&m)) {
		fprintf(stderr, "mars-camera: no runtime directory\n");
		return 1;
	}
	read_chosen(&m);
	m.listener = open_listener(&m, CAMERA_WANT_SOCKET, MOST_HOLDERS);
	if (m.listener < 0)
		perror("mars-camera: the preview's socket");
	m.feed_listener = open_listener(&m, CAMERA_FEED_SOCKET, 1);
	if (m.feed_listener < 0)
		perror("mars-camera: the feed socket");

	signal(SIGPIPE, SIG_IGN);
	sigset_t mask;
	sigemptyset(&mask);
	sigaddset(&mask, SIGCHLD);
	sigaddset(&mask, SIGTERM);
	sigaddset(&mask, SIGINT);
	sigaddset(&mask, SIGUSR1);
	sigprocmask(SIG_BLOCK, &mask, NULL);
	m.signals = signalfd(-1, &mask, SFD_CLOEXEC);
	m.grace = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
	m.restart = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
	m.fill = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
	m.stall = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
	if (m.signals < 0 || m.grace < 0 || m.restart < 0 || m.fill < 0 || m.stall < 0) {
		perror("mars-camera: setup");
		return 1;
	}
	write_state(&m);
	say("watching %s", device_path);
	read_switch(&m);

	for (;;) {
		struct writer *remote = &m.writers[REMOTE];
		struct pollfd fds[POLL_HOLDERS + MOST_HOLDERS] = {
			[POLL_DEVICE] = { .fd = m.device, .events = POLLPRI },
			[POLL_SIGNALS] = { .fd = m.signals, .events = POLLIN },
			[POLL_GRACE] = { .fd = m.grace, .events = POLLIN },
			[POLL_RESTART] = { .fd = m.restart, .events = POLLIN },
			[POLL_FILL] = { .fd = m.fill, .events = POLLIN },
			[POLL_STALL] = { .fd = m.stall, .events = POLLIN },
			[POLL_LISTENER] = { .fd = m.listener, .events = POLLIN },
			[POLL_FEED_LISTENER] = { .fd = m.feed_listener, .events = POLLIN },
			[POLL_FEED] = { .fd = m.feed, .events = POLLIN },
			[POLL_REMOTE_FEED] = { .fd = remote->unsent_done < remote->unsent_length ? remote->feed : -1,
					       .events = POLLOUT },
		};
		for (int k = 0; k < KINDS; k++)
			fds[POLL_SAID + k] = (struct pollfd){ .fd = m.writers[k].said, .events = POLLIN };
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
		for (int k = 0; k < KINDS; k++)
			if (fds[POLL_SAID + k].revents && m.writers[k].said == fds[POLL_SAID + k].fd)
				on_said(&m, k);
		if (fds[POLL_FILL].revents & POLLIN && drain_timer(m.fill))
			write_fill(&m);
		if (fds[POLL_STALL].revents & POLLIN)
			on_stall(&m);
		if (fds[POLL_GRACE].revents & POLLIN)
			on_grace(&m);
		if (fds[POLL_RESTART].revents & POLLIN)
			on_restart(&m);
		if (fds[POLL_REMOTE_FEED].revents && remote->feed == fds[POLL_REMOTE_FEED].fd)
			flush_unsent(remote);
		if (fds[POLL_FEED].revents && m.feed == fds[POLL_FEED].fd)
			on_feed(&m);
		if (fds[POLL_FEED_LISTENER].revents & POLLIN)
			on_feed_arrived(&m);
		for (int i = holder_count - 1; i >= 0; i--)
			if (fds[POLL_HOLDERS + i].revents)
				on_holder_event(&m, i);
		if (fds[POLL_LISTENER].revents & POLLIN)
			on_holder_arrived(&m);
		if ((fds[POLL_SIGNALS].revents & POLLIN) && !on_signal(&m))
			break;
	}
	stop_all(&m);
	write_state(&m);
	return 0;
}
