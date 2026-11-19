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

enum key { EXPOSURE, SHADOWS, WARMTH, SATURATION, CONTRAST, BRIGHTNESS, SKIN, DENOISE, SHARPNESS, KEY_COUNT };

static const struct {
	const char *name;
	double neutral;
} keys[KEY_COUNT] = {
	[EXPOSURE] = { "exposure", 0 },	    [SHADOWS] = { "shadows", 0 },	[WARMTH] = { "warmth", 0 },
	[SATURATION] = { "saturation", 100 }, [CONTRAST] = { "contrast", 100 }, [BRIGHTNESS] = { "brightness", 0 },
	[SKIN] = { "skin", 0 },		    [DENOISE] = { "denoise", 0 },	[SHARPNESS] = { "sharpness", 0 },
};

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
	bool upside_down;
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
	bool announced;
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

static const char *direction(bool upside_down, bool mirror)
{
	if (upside_down)
		return mirror ? "vert" : "180";
	return mirror ? "horiz" : "identity";
}

static void apply_choices(struct stream *s)
{
	const double *v = s->choices.value;
	if (s->turn)
		gst_util_set_object_arg(G_OBJECT(s->turn), "video-direction", direction(s->upside_down, s->choices.mirror));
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
	if (choices.fps != s->choices.fps) {
		s->exit_code = EXIT_RESTART_NOW;
		g_main_loop_quit(s->loop);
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

static char *pipeline_description(bool hal, int fps, bool upside_down, bool mirror, const char *preview_socket)
{
	char *source = hal ? g_strdup_printf("icamerasrc name=hal buffer-count=%d blc-area-mode=on ae-region=\"%d,%d,%d,%d,1;\" ! "
					     "video/x-raw,format=NV12,width=%d,height=%d,framerate=%d/1",
					     HAL_BUFFERS, CAMERA_WIDTH / 2 - METERED_HALF_SIZE,
					     CAMERA_HEIGHT / 2 - METERED_HALF_SIZE, CAMERA_WIDTH / 2 + METERED_HALF_SIZE,
					     CAMERA_HEIGHT / 2 + METERED_HALF_SIZE, CAMERA_WIDTH, CAMERA_HEIGHT, fps)
			   : g_strdup_printf("libcamerasrc ! video/x-raw,width=%d,height=%d,framerate=%d/1", CAMERA_WIDTH,
					     CAMERA_HEIGHT, fps);
	const char *turn = direction(upside_down, mirror);
	const char *branch = "queue max-size-buffers=2";
	char *picture = g_strdup_printf("video/x-raw(memory:VAMemory),format=NV12,width=%d,height=%d", PREVIEW_WIDTH,
					PREVIEW_HEIGHT);
	char *description = g_strdup_printf(
		"%s ! identity name=clean ! vapostproc name=turn video-direction=%s ! video/x-raw(memory:VAMemory),format=NV12,width=%d,height=%d ! tee name=camera "
		"camera. ! %s ! vapostproc name=post ! video/x-raw(memory:VAMemory),format=NV12 ! tee name=looked "
		"looked. ! %s ! vapostproc ! video/x-raw,format=YUY2,width=%d,height=%d ! fdsink fd=%d sync=false "
		"camera. ! %s ! valve name=plain_gate drop=true ! vapostproc ! %s ! stack.sink_0 "
		"looked. ! %s ! valve name=look_gate drop=true ! vapostproc ! %s ! stack.sink_1 "
		"vacompositor name=stack sink_1::ypos=%d ! "
		"video/x-raw,format=NV12,width=%d,height=%d ! shmsink socket-path=%s wait-for-connection=false sync=false async=false",
		source, turn, CAMERA_WIDTH, CAMERA_HEIGHT, branch, branch, CAMERA_WIDTH, CAMERA_HEIGHT, CAMERA_FRAMES_FD,
		branch, picture, branch, picture, PREVIEW_HEIGHT, PREVIEW_WIDTH, 2 * PREVIEW_HEIGHT, preview_socket);
	g_free(source);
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

static GstPadProbeReturn on_first_frame(GstPad *pad, GstPadProbeInfo *info, gpointer data)
{
	(void)pad;
	(void)info;
	struct stream *s = data;
	if (!s->announced) {
		s->announced = true;
		if (dprintf(CAMERA_READY_FD, "%s\n", s->source_name) < 0 && errno != EBADF)
			perror("mars-camera-stream: ready");
		close(CAMERA_READY_FD);
	}
	return GST_PAD_PROBE_REMOVE;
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
		s->exit_code = 1;
		g_main_loop_quit(s->loop);
	} else if (GST_MESSAGE_TYPE(message) == GST_MESSAGE_EOS) {
		s->exit_code = 1;
		g_main_loop_quit(s->loop);
	}
	return G_SOURCE_CONTINUE;
}

static gboolean on_terminate(gpointer data)
{
	struct stream *s = data;
	g_main_loop_quit(s->loop);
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

static void watch_first_frame(struct stream *s)
{
	GstElement *post = named(s->pipeline, "post");
	GstPad *pad = gst_element_get_static_pad(post, "src");
	gst_pad_add_probe(pad, GST_PAD_PROBE_TYPE_BUFFER, on_first_frame, s, NULL);
	gst_object_unref(pad);
	gst_object_unref(post);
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

int main(int argc, char **argv)
{
	gst_init(&argc, &argv);
	struct stream s = { .exit_code = 0 };
	s.config_path = g_build_filename(g_get_user_config_dir(), "mars", "camera.conf", NULL);
	s.choices = read_choices(s.config_path);
	bool hal = hal_available();
	s.source_name = hal ? "intel" : "libcamera";

	char *runtime = g_build_filename(g_get_user_runtime_dir(), CAMERA_RUNTIME_DIR, NULL);
	g_mkdir_with_parents(runtime, 0700);
	char *preview_socket = g_build_filename(runtime, CAMERA_PREVIEW_SOCKET, NULL);
	unlink(preview_socket);

	s.upside_down = hal && sensor_rotation() == 180;
	char *description = pipeline_description(hal, s.choices.fps, s.upside_down, s.choices.mirror, preview_socket);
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
	s.plain_gate = named(s.pipeline, "plain_gate");
	s.look_gate = named(s.pipeline, "look_gate");
	apply_choices(&s);
	watch_first_frame(&s);
	watch_clean_frames(&s);
	watch_preview_clients(&s);

	s.loop = g_main_loop_new(NULL, FALSE);
	GstBus *bus = gst_element_get_bus(s.pipeline);
	gst_bus_add_watch(bus, on_bus, &s);
	gst_object_unref(bus);
	g_unix_signal_add(SIGTERM, on_terminate, &s);
	g_unix_signal_add(SIGINT, on_terminate, &s);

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
	g_main_loop_run(s.loop);
	gst_element_set_state(s.pipeline, GST_STATE_NULL);
	denoiser_free(s.denoiser);
	unlink(preview_socket);
	return s.exit_code;
}
