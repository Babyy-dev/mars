#include <errno.h>
#include <fcntl.h>
#include <glob.h>
#include <linux/videodev2.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>

#include <gio/gio.h>
#include <glib-unix.h>
#include <gst/gst.h>
#include <gst/video/video.h>

#include "camera.h"
#include "denoise.h"

#define EXIT_RESTART_NOW 75
#define FPS_DEFAULT 30
#define FPS_LOWEST 5
#define KELVIN_AT_NO_WARMTH 4000
#define KELVIN_PER_WARMTH 15
#define KELVIN_SPREAD 200
#define METERED_HALF_SIZE 200
#define WDR_NEUTRAL 100
#define SKIN_TONE_OFF 3
#define SKIN_TONE_SPAN 6
#define SHARPEN_OFF 44
#define SHARPEN_MOST 64
#define HAL_BUFFERS 10
#define HOLD_INTERVAL_MS 25
#define HOLD_AFTER_US 50000
#define FEED_READ_SIZE (256 << 10)
#define MOST_UNIT (16 << 20)

enum key { EXPOSURE, SHADOWS, WARMTH, SATURATION, CONTRAST, BRIGHTNESS, SKIN, DENOISE, SHARPNESS, KEY_COUNT };

static const struct {
	const char *name;
	double neutral;
} keys[KEY_COUNT] = {
	[EXPOSURE] = { "exposure", 0 },	    [SHADOWS] = { "shadows", 0 },	[WARMTH] = { "warmth", 0 },
	[SATURATION] = { "saturation", 100 }, [CONTRAST] = { "contrast", 100 }, [BRIGHTNESS] = { "brightness", 0 },
	[SKIN] = { "skin", 0 },		    [DENOISE] = { "denoise", 0 },	[SHARPNESS] = { "sharpness", 0 },
};

struct stream;

static void finish(struct stream *s, int exit_code);

struct choices {
	double value[KEY_COUNT];
	int fps;
	bool mirror;
};

struct stream {
	GMainLoop *loop;
	GstElement *pipeline;
	GstElement *hal;
	GstElement *post;
	GstElement *turn;
	GstElement *feed;
	bool remote;
	int rotation;
	GstElement *plain_gate;
	GstElement *look_gate;
	struct denoiser *denoiser;
	GstVideoInfo frame_info;
	bool frame_info_known;
	gint denoise_percent;
	char *config_path;
	const char *source_name;
	struct choices choices;
	gint preview_clients;
	int exit_code;
	GMutex gate_lock;
	bool gate_open;
	GstBuffer *shown;
	gint64 last_write;
	GstBuffer *waiting;
	GstVideoInfo out_info;
	bool out_known;
	guint8 *packed;
	guint8 *inbox;
	gsize inbox_length;
	gsize inbox_size;
};

static void set_number(GstElement *element, const char *property, double value)
{
	if (!element)
		return;
	GParamSpec *spec = g_object_class_find_property(G_OBJECT_GET_CLASS(element), property);
	if (G_IS_PARAM_SPEC_INT(spec)) {
		GParamSpecInt *range = G_PARAM_SPEC_INT(spec);
		int rounded = (int)(value < 0 ? value - 0.5 : value + 0.5);
		g_object_set(element, property, CLAMP(rounded, range->minimum, range->maximum), NULL);
	} else if (G_IS_PARAM_SPEC_FLOAT(spec)) {
		GParamSpecFloat *range = G_PARAM_SPEC_FLOAT(spec);
		g_object_set(element, property, (float)CLAMP(value, range->minimum, range->maximum), NULL);
	}
}

static void apply_warmth(GstElement *hal, double warmth)
{
	if (!hal)
		return;
	if (warmth == 0) {
		gst_util_set_object_arg(G_OBJECT(hal), "awb-mode", "auto");
		return;
	}
	int kelvin = KELVIN_AT_NO_WARMTH + (int)(KELVIN_PER_WARMTH * warmth);
	char range[32];
	snprintf(range, sizeof(range), "%d~%d", kelvin - KELVIN_SPREAD, kelvin + KELVIN_SPREAD);
	g_object_set(hal, "cct-range", range, NULL);
	gst_util_set_object_arg(G_OBJECT(hal), "awb-mode", "cct_range");
}

static double sharpen_for(double sharpness)
{
	double room = sharpness < 0 ? SHARPEN_OFF : SHARPEN_MOST - SHARPEN_OFF;
	return SHARPEN_OFF + room * sharpness / 100;
}

static const char *direction(int rotation, bool mirror)
{
	switch (rotation) {
	case 90:
		return mirror ? "ul-lr" : "90r";
	case 180:
		return mirror ? "vert" : "180";
	case 270:
		return mirror ? "ur-ll" : "90l";
	default:
		return mirror ? "horiz" : "identity";
	}
}

static void apply_choices(struct stream *s)
{
	const double *v = s->choices.value;
	if (s->turn)
		gst_util_set_object_arg(G_OBJECT(s->turn), "video-direction", direction(s->rotation, s->choices.mirror));
	set_number(s->hal, "ev", v[EXPOSURE]);
	set_number(s->hal, "wdr-level", WDR_NEUTRAL + v[SHADOWS]);
	apply_warmth(s->hal, v[WARMTH]);
	set_number(s->post, "saturation", v[SATURATION] / 100);
	set_number(s->post, "contrast", v[CONTRAST] / 100);
	set_number(s->post, "brightness", v[BRIGHTNESS]);
	set_number(s->post, "skin-tone", SKIN_TONE_OFF + SKIN_TONE_SPAN * v[SKIN] / 100);
	g_atomic_int_set(&s->denoise_percent, (gint)v[DENOISE]);
	set_number(s->post, "sharpen", sharpen_for(v[SHARPNESS]));
}

static struct choices read_choices(const char *path)
{
	struct choices choices = { .fps = FPS_DEFAULT };
	for (int k = 0; k < KEY_COUNT; k++)
		choices.value[k] = keys[k].neutral;
	FILE *file = fopen(path, "r");
	if (!file)
		return choices;
	char line[256];
	while (fgets(line, sizeof(line), file)) {
		char name[64];
		double value;
		if (sscanf(line, " %63[a-z_] = %lf", name, &value) != 2)
			continue;
		if (strcmp(name, "fps") == 0)
			choices.fps = CLAMP((int)value, FPS_LOWEST, FPS_DEFAULT);
		if (strcmp(name, "mirror") == 0)
			choices.mirror = value != 0;
		for (int k = 0; k < KEY_COUNT; k++)
			if (strcmp(name, keys[k].name) == 0)
				choices.value[k] = value;
	}
	fclose(file);
	return choices;
}

static void on_config_changed(GFileMonitor *monitor, GFile *file, GFile *other, GFileMonitorEvent event, gpointer data)
{
	(void)monitor;
	(void)file;
	(void)other;
	struct stream *s = data;
	if (event != G_FILE_MONITOR_EVENT_CHANGES_DONE_HINT && event != G_FILE_MONITOR_EVENT_CREATED &&
	    event != G_FILE_MONITOR_EVENT_MOVED_IN && event != G_FILE_MONITOR_EVENT_RENAMED)
		return;
	struct choices choices = read_choices(s->config_path);
	if (choices.fps != s->choices.fps && !s->remote) {
		finish(s, EXIT_RESTART_NOW);
		return;
	}
	s->choices = choices;
	apply_choices(s);
}

static int sensor_rotation(void)
{
	glob_t found;
	int rotation = 0;
	if (glob("/dev/v4l-subdev*", 0, NULL, &found) != 0)
		return 0;
	for (size_t i = 0; i < found.gl_pathc; i++) {
		int fd = open(found.gl_pathv[i], O_RDWR | O_CLOEXEC);
		if (fd < 0)
			continue;
		struct v4l2_control control = { .id = V4L2_CID_CAMERA_SENSOR_ROTATION };
		if (ioctl(fd, VIDIOC_G_CTRL, &control) == 0) {
			rotation = control.value;
			struct v4l2_control hflip = { .id = V4L2_CID_HFLIP, .value = 0 };
			struct v4l2_control vflip = { .id = V4L2_CID_VFLIP, .value = 0 };
			ioctl(fd, VIDIOC_S_CTRL, &hflip);
			ioctl(fd, VIDIOC_S_CTRL, &vflip);
			close(fd);
			break;
		}
		close(fd);
	}
	globfree(&found);
	return rotation;
}

static bool hal_available(void)
{
	if (access("/dev/ipu7-psys0", R_OK | W_OK) != 0)
		return false;
	GstElementFactory *factory = gst_element_factory_find("icamerasrc");
	if (!factory)
		return false;
	gst_object_unref(factory);
	return true;
}

static char *camera_source(bool hal, int fps)
{
	if (!hal)
		return g_strdup_printf("libcamerasrc ! video/x-raw,width=%d,height=%d,framerate=%d/1 ! identity name=clean",
				       CAMERA_WIDTH, CAMERA_HEIGHT, fps);
	return g_strdup_printf("icamerasrc name=hal buffer-count=%d blc-area-mode=on ae-region=\"%d,%d,%d,%d,1;\" ! "
			       "video/x-raw,format=NV12,width=%d,height=%d,framerate=%d/1 ! identity name=clean",
			       HAL_BUFFERS, CAMERA_WIDTH / 2 - METERED_HALF_SIZE, CAMERA_HEIGHT / 2 - METERED_HALF_SIZE,
			       CAMERA_WIDTH / 2 + METERED_HALF_SIZE, CAMERA_HEIGHT / 2 + METERED_HALF_SIZE, CAMERA_WIDTH,
			       CAMERA_HEIGHT, fps);
}

static char *remote_source(void)
{
	return g_strdup("appsrc name=feed is-live=true do-timestamp=true format=time "
			"caps=\"video/x-h264,stream-format=byte-stream,alignment=au\" ! h264parse ! vah264dec");
}

static char *pipeline_description(const char *source, const char *turn_options, const char *turn,
				  const char *preview_socket)
{
	const char *branch = "queue max-size-buffers=2";
	char *picture = g_strdup_printf("video/x-raw(memory:VAMemory),format=NV12,width=%d,height=%d", PREVIEW_WIDTH,
					PREVIEW_HEIGHT);
	char *description = g_strdup_printf(
		"%s ! vapostproc name=turn %svideo-direction=%s ! video/x-raw(memory:VAMemory),format=NV12,width=%d,height=%d ! tee name=camera "
		"camera. ! %s ! vapostproc name=post ! video/x-raw(memory:VAMemory),format=NV12 ! tee name=looked "
		"looked. ! %s ! vapostproc ! video/x-raw,format=YUY2,width=%d,height=%d ! fakesink name=out signal-handoffs=true sync=false "
		"camera. ! %s ! valve name=plain_gate drop=true ! vapostproc ! %s ! stack.sink_0 "
		"looked. ! %s ! valve name=look_gate drop=true ! vapostproc ! %s ! stack.sink_1 "
		"vacompositor name=stack sink_1::ypos=%d ! "
		"video/x-raw,format=NV12,width=%d,height=%d ! shmsink socket-path=%s wait-for-connection=false sync=false async=false",
		source, turn_options, turn, CAMERA_WIDTH, CAMERA_HEIGHT, branch, branch, CAMERA_WIDTH, CAMERA_HEIGHT,
		branch, picture, branch, picture, PREVIEW_HEIGHT, PREVIEW_WIDTH, 2 * PREVIEW_HEIGHT, preview_socket);
	g_free(picture);
	return description;
}

static void open_preview_gates(struct stream *s, bool open)
{
	g_object_set(s->plain_gate, "drop", !open, NULL);
	g_object_set(s->look_gate, "drop", !open, NULL);
}

static void on_preview_client(GstElement *sink, gint client, gpointer data)
{
	(void)sink;
	(void)client;
	struct stream *s = data;
	if (g_atomic_int_add(&s->preview_clients, 1) == 0)
		open_preview_gates(s, true);
}

static void on_preview_client_gone(GstElement *sink, gint client, gpointer data)
{
	(void)sink;
	(void)client;
	struct stream *s = data;
	if (g_atomic_int_dec_and_test(&s->preview_clients))
		open_preview_gates(s, false);
}

static GstPadProbeReturn on_clean_frame(GstPad *pad, GstPadProbeInfo *info, gpointer data)
{
	struct stream *s = data;
	gint percent = g_atomic_int_get(&s->denoise_percent);
	if (!s->frame_info_known) {
		GstCaps *caps = gst_pad_get_current_caps(pad);
		if (!caps)
			return GST_PAD_PROBE_OK;
		s->frame_info_known = true;
		if (gst_video_info_from_caps(&s->frame_info, caps) &&
		    GST_VIDEO_INFO_FORMAT(&s->frame_info) == GST_VIDEO_FORMAT_NV12)
			s->denoiser = denoiser_new(GST_VIDEO_INFO_WIDTH(&s->frame_info), GST_VIDEO_INFO_HEIGHT(&s->frame_info));
		gst_caps_unref(caps);
	}
	if (!s->denoiser)
		return GST_PAD_PROBE_OK;
	if (percent <= 0) {
		denoiser_forget(s->denoiser);
		return GST_PAD_PROBE_OK;
	}
	GstBuffer *buffer = gst_buffer_make_writable(GST_PAD_PROBE_INFO_BUFFER(info));
	GST_PAD_PROBE_INFO_DATA(info) = buffer;
	GstVideoFrame frame;
	if (!gst_video_frame_map(&frame, &s->frame_info, buffer, GST_MAP_READWRITE))
		return GST_PAD_PROBE_OK;
	struct nv12 picture = {
		.y = GST_VIDEO_FRAME_PLANE_DATA(&frame, 0),
		.uv = GST_VIDEO_FRAME_PLANE_DATA(&frame, 1),
		.width = GST_VIDEO_FRAME_WIDTH(&frame),
		.height = GST_VIDEO_FRAME_HEIGHT(&frame),
		.stride_y = GST_VIDEO_FRAME_PLANE_STRIDE(&frame, 0),
		.stride_uv = GST_VIDEO_FRAME_PLANE_STRIDE(&frame, 1),
	};
	denoiser_run(s->denoiser, &picture, percent / 100.0);
	gst_video_frame_unmap(&frame);
	return GST_PAD_PROBE_OK;
}

static void tell(const char *word, const char *detail)
{
	char line[64];
	int length = snprintf(line, sizeof(line), detail ? "%s %s\n" : "%s\n", word, detail);
	if (write(CAMERA_READY_FD, line, (size_t)length) < 0 && errno != EBADF && errno != EPIPE)
		perror("mars-camera-stream: telling the monitor");
}

static bool write_all(int fd, const guint8 *data, gsize size, bool from_start)
{
	gsize done = 0;
	while (done < size) {
		ssize_t wrote = from_start ? pwrite(fd, data + done, size - done, (off_t)done)
					   : write(fd, data + done, size - done);
		if (wrote < 0 && errno == EINTR)
			continue;
		if (wrote <= 0)
			return false;
		done += (gsize)wrote;
	}
	return true;
}

static bool put_frame(struct stream *s, int fd, GstBuffer *buffer, bool from_start)
{
	GstVideoFrame frame;
	if (!s->out_known || !gst_video_frame_map(&frame, &s->out_info, buffer, GST_MAP_READ))
		return false;
	const guint8 *data = GST_VIDEO_FRAME_PLANE_DATA(&frame, 0);
	gsize stride = (gsize)GST_VIDEO_FRAME_PLANE_STRIDE(&frame, 0);
	gsize row = CAMERA_WIDTH * 2;
	if (stride != row) {
		if (!s->packed)
			s->packed = g_malloc(CAMERA_FRAME_SIZE);
		for (gsize y = 0; y < CAMERA_HEIGHT; y++)
			memcpy(s->packed + y * row, data + y * stride, row);
		data = s->packed;
	}
	bool written = write_all(fd, data, CAMERA_FRAME_SIZE, from_start);
	gst_video_frame_unmap(&frame);
	return written;
}

static void show_locked(struct stream *s, GstBuffer *buffer)
{
	if (put_frame(s, CAMERA_FRAMES_FD, buffer, false)) {
		gst_buffer_replace(&s->shown, buffer);
		s->last_write = g_get_monotonic_time();
	}
}

static void on_frame(GstElement *sink, GstBuffer *buffer, GstPad *pad, gpointer data)
{
	(void)sink;
	struct stream *s = data;
	if (!s->out_known) {
		GstCaps *caps = gst_pad_get_current_caps(pad);
		if (!caps)
			return;
		s->out_known = gst_video_info_from_caps(&s->out_info, caps);
		gst_caps_unref(caps);
	}
	g_mutex_lock(&s->gate_lock);
	if (s->gate_open) {
		show_locked(s, buffer);
	} else {
		gst_buffer_replace(&s->waiting, buffer);
		tell(CAMERA_SAID_READY, s->source_name);
	}
	g_mutex_unlock(&s->gate_lock);
}

static void open_gate(struct stream *s)
{
	g_mutex_lock(&s->gate_lock);
	s->gate_open = true;
	if (s->waiting)
		show_locked(s, s->waiting);
	gst_buffer_replace(&s->waiting, NULL);
	g_mutex_unlock(&s->gate_lock);
}

static void close_gate(struct stream *s)
{
	g_mutex_lock(&s->gate_lock);
	bool held = s->shown && put_frame(s, CAMERA_HELD_FD, s->shown, true);
	s->gate_open = false;
	gst_buffer_replace(&s->shown, NULL);
	gst_buffer_replace(&s->waiting, NULL);
	g_mutex_unlock(&s->gate_lock);
	tell(held ? CAMERA_SAID_HELD : CAMERA_SAID_SHUT, NULL);
}

static void finish(struct stream *s, int exit_code)
{
	close_gate(s);
	s->exit_code = exit_code;
	g_main_loop_quit(s->loop);
}

static gboolean on_gate(gint fd, GIOCondition condition, gpointer data)
{
	(void)condition;
	struct stream *s = data;
	char said[16];
	ssize_t got = read(fd, said, sizeof(said));
	if (got < 0 && (errno == EINTR || errno == EAGAIN))
		return G_SOURCE_CONTINUE;
	if (got <= 0) {
		finish(s, 0);
		return G_SOURCE_REMOVE;
	}
	for (ssize_t i = 0; i < got; i++) {
		if (said[i] == CAMERA_GATE_OPEN)
			open_gate(s);
		else if (said[i] == CAMERA_GATE_CLOSE)
			close_gate(s);
	}
	return G_SOURCE_CONTINUE;
}

static gboolean on_hold_tick(gpointer data)
{
	struct stream *s = data;
	g_mutex_lock(&s->gate_lock);
	if (s->gate_open && s->shown && g_get_monotonic_time() - s->last_write >= HOLD_AFTER_US)
		show_locked(s, s->shown);
	g_mutex_unlock(&s->gate_lock);
	return G_SOURCE_CONTINUE;
}

static void push_unit(struct stream *s, const guint8 *unit, gsize length)
{
	int rotation = unit[1] | unit[2] << 8;
	if (rotation != s->rotation) {
		s->rotation = rotation;
		gst_util_set_object_arg(G_OBJECT(s->turn), "video-direction", direction(s->rotation, s->choices.mirror));
	}
	GstBuffer *buffer = gst_buffer_new_memdup(unit + CAMERA_AU_HEADER_SIZE, length - CAMERA_AU_HEADER_SIZE);
	if (!(unit[0] & CAMERA_KEYFRAME_BIT))
		GST_BUFFER_FLAG_SET(buffer, GST_BUFFER_FLAG_DELTA_UNIT);
	GstFlowReturn flow;
	g_signal_emit_by_name(s->feed, "push-buffer", buffer, &flow);
	gst_buffer_unref(buffer);
}

static gboolean on_feed(gint fd, GIOCondition condition, gpointer data)
{
	(void)condition;
	struct stream *s = data;
	for (;;) {
		if (s->inbox_size - s->inbox_length < FEED_READ_SIZE) {
			s->inbox_size = s->inbox_length + FEED_READ_SIZE;
			s->inbox = g_realloc(s->inbox, s->inbox_size);
		}
		ssize_t got = read(fd, s->inbox + s->inbox_length, s->inbox_size - s->inbox_length);
		if (got < 0 && errno == EINTR)
			continue;
		if (got < 0 && errno == EAGAIN)
			return G_SOURCE_CONTINUE;
		if (got <= 0) {
			finish(s, 0);
			return G_SOURCE_REMOVE;
		}
		s->inbox_length += (gsize)got;
		gsize used = 0;
		while (s->inbox_length - used >= 4) {
			const guint8 *head = s->inbox + used;
			gsize length = head[0] | head[1] << 8 | head[2] << 16 | (gsize)head[3] << 24;
			if (length <= CAMERA_AU_HEADER_SIZE || length > MOST_UNIT) {
				fprintf(stderr, "mars-camera-stream: a broken unit from the monitor\n");
				finish(s, 1);
				return G_SOURCE_REMOVE;
			}
			if (s->inbox_length - used < 4 + length)
				break;
			push_unit(s, head + 4, length);
			used += 4 + length;
		}
		memmove(s->inbox, s->inbox + used, s->inbox_length - used);
		s->inbox_length -= used;
	}
}

static gboolean on_bus(GstBus *bus, GstMessage *message, gpointer data)
{
	(void)bus;
	struct stream *s = data;
	if (GST_MESSAGE_TYPE(message) == GST_MESSAGE_ERROR) {
		GError *error = NULL;
		gst_message_parse_error(message, &error, NULL);
		fprintf(stderr, "mars-camera-stream: %s\n", error->message);
		g_error_free(error);
		finish(s, 1);
	} else if (GST_MESSAGE_TYPE(message) == GST_MESSAGE_EOS) {
		finish(s, 1);
	}
	return G_SOURCE_CONTINUE;
}

static gboolean on_terminate(gpointer data)
{
	finish(data, 0);
	return G_SOURCE_REMOVE;
}

static GstElement *named(GstElement *pipeline, const char *name)
{
	return gst_bin_get_by_name(GST_BIN(pipeline), name);
}

static void watch_clean_frames(struct stream *s)
{
	GstElement *clean = named(s->pipeline, "clean");
	GstPad *pad = gst_element_get_static_pad(clean, "sink");
	gst_pad_add_probe(pad, GST_PAD_PROBE_TYPE_BUFFER, on_clean_frame, s, NULL);
	gst_object_unref(pad);
	gst_object_unref(clean);
}

static void watch_output(struct stream *s)
{
	GstElement *out = named(s->pipeline, "out");
	g_signal_connect(out, "handoff", G_CALLBACK(on_frame), s);
	gst_object_unref(out);
}

static void watch_preview_clients(struct stream *s)
{
	GstIterator *sinks = gst_bin_iterate_sinks(GST_BIN(s->pipeline));
	GValue item = G_VALUE_INIT;
	while (gst_iterator_next(sinks, &item) == GST_ITERATOR_OK) {
		GstElement *sink = g_value_get_object(&item);
		if (g_signal_lookup("client-connected", G_OBJECT_TYPE(sink))) {
			g_signal_connect(sink, "client-connected", G_CALLBACK(on_preview_client), s);
			g_signal_connect(sink, "client-disconnected", G_CALLBACK(on_preview_client_gone), s);
		}
		g_value_reset(&item);
	}
	g_value_unset(&item);
	gst_iterator_free(sinks);
}

static bool still_ours(const char *path, const struct stat *made)
{
	struct stat now;
	return made->st_ino && stat(path, &now) == 0 && now.st_ino == made->st_ino && now.st_dev == made->st_dev;
}

int main(int argc, char **argv)
{
	gst_init(&argc, &argv);
	struct stream s = { .exit_code = 0 };
	g_mutex_init(&s.gate_lock);
	s.remote = argc > 1 && strcmp(argv[1], CAMERA_REMOTE_FLAG) == 0;
	s.config_path = g_build_filename(g_get_user_config_dir(), "mars", "camera.conf", NULL);
	s.choices = read_choices(s.config_path);
	bool hal = !s.remote && hal_available();
	s.source_name = s.remote ? "remote" : hal ? "intel" : "libcamera";

	char *runtime = g_build_filename(g_get_user_runtime_dir(), CAMERA_RUNTIME_DIR, NULL);
	g_mkdir_with_parents(runtime, 0700);
	char *preview_socket = g_build_filename(runtime, CAMERA_PREVIEW_SOCKET, NULL);
	unlink(preview_socket);

	s.rotation = hal && sensor_rotation() == 180 ? 180 : 0;
	char *source = s.remote ? remote_source() : camera_source(hal, s.choices.fps);
	char *description = pipeline_description(source, s.remote ? "add-borders=true " : "",
						 direction(s.rotation, s.choices.mirror), preview_socket);
	g_free(source);
	GError *error = NULL;
	s.pipeline = gst_parse_launch(description, &error);
	if (error) {
		fprintf(stderr, "mars-camera-stream: %s\n", error->message);
		return 1;
	}
	fprintf(stderr, "mars-camera-stream: %s\n", description);
	g_free(description);
	s.hal = named(s.pipeline, "hal");
	s.post = named(s.pipeline, "post");
	s.turn = named(s.pipeline, "turn");
	s.feed = named(s.pipeline, "feed");
	s.plain_gate = named(s.pipeline, "plain_gate");
	s.look_gate = named(s.pipeline, "look_gate");
	apply_choices(&s);
	watch_output(&s);
	if (!s.remote)
		watch_clean_frames(&s);
	watch_preview_clients(&s);

	s.loop = g_main_loop_new(NULL, FALSE);
	GstBus *bus = gst_element_get_bus(s.pipeline);
	gst_bus_add_watch(bus, on_bus, &s);
	gst_object_unref(bus);
	g_unix_signal_add(SIGTERM, on_terminate, &s);
	g_unix_signal_add(SIGINT, on_terminate, &s);
	g_unix_fd_add(CAMERA_GATE_FD, G_IO_IN | G_IO_HUP | G_IO_ERR, on_gate, &s);
	if (s.remote) {
		fcntl(CAMERA_FEED_FD, F_SETFL, O_NONBLOCK);
		g_unix_fd_add(CAMERA_FEED_FD, G_IO_IN | G_IO_HUP | G_IO_ERR, on_feed, &s);
	}
	g_timeout_add(HOLD_INTERVAL_MS, on_hold_tick, &s);

	char *config_dir = g_path_get_dirname(s.config_path);
	GFile *dir = g_file_new_for_path(config_dir);
	g_file_make_directory_with_parents(dir, NULL, NULL);
	GFileMonitor *watch = g_file_monitor_directory(dir, G_FILE_MONITOR_WATCH_MOVES, NULL, NULL);
	if (watch)
		g_signal_connect(watch, "changed", G_CALLBACK(on_config_changed), &s);

	if (gst_element_set_state(s.pipeline, GST_STATE_PLAYING) == GST_STATE_CHANGE_FAILURE) {
		fprintf(stderr, "mars-camera-stream: the pipeline didn't start\n");
		return 1;
	}
	struct stat made = { 0 };
	stat(preview_socket, &made);
	g_main_loop_run(s.loop);
	gst_element_set_state(s.pipeline, GST_STATE_NULL);
	denoiser_free(s.denoiser);
	if (still_ours(preview_socket, &made))
		unlink(preview_socket);
	return s.exit_code;
}
