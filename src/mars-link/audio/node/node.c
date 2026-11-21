#include <endian.h>
#include <errno.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <unistd.h>

#include <opus/opus.h>
#include <pipewire/pipewire.h>
#include <spa/param/audio/format-utils.h>
#include <spa/param/latency-utils.h>
#include <spa/utils/dll.h>
#include <spa/utils/result.h>
#include <spa/utils/ringbuffer.h>

#define LINK_FD 0
#define RATE 48000
#define NS_PER_SECOND 1000000000LL
#define SPEAKER_CHANNELS 2
#define PACKET_FRAMES 480
#define SPEAKER_BITRATE 128000
#define QUIET_FRAMES (RATE * 2)
#define MOST_OPUS_BYTES 1500
#define MOST_MESSAGE_BYTES (1 + 8 + MOST_OPUS_BYTES)
#define MOST_DECODED_FRAMES 5760
#define MOST_LOST_PACKETS 5
#define RING_FRAMES 65536
#define RING_MASK (RING_FRAMES - 1)
#define DEFAULT_TARGET_NS 40000000LL
#define EXCESS_TARGETS 4
#define DLL_PERIOD_FRAMES 1024
#define POD_BYTES 1024
#define USAGE_EXIT 2

enum mode { SPEAKER, MICROPHONE };

enum told {
	TOLD_SOUNDING = 'A',
	TOLD_QUIET = 'Q',
	TOLD_PACKET = 'P',
	TOLD_LATENCY = 'L',
	TOLD_TARGET = 'T',
	TOLD_RECORDING = 'R',
	TOLD_IDLE = 'I',
	TOLD_READY = 'O',
};

struct node {
	enum mode mode;
	struct pw_main_loop *loop;
	struct pw_stream *stream;
	struct spa_hook stream_listener;
	OpusEncoder *encoder;
	OpusDecoder *decoder;
	int lookahead_frames;
	float staged[PACKET_FRAMES * SPEAKER_CHANNELS];
	uint32_t staged_frames;
	int64_t staged_at;
	uint32_t silent_frames;
	bool sounding;
	int64_t latency_ns;
	struct spa_ringbuffer ring;
	float ring_samples[RING_FRAMES];
	struct spa_dll dll;
	uint32_t target_frames;
	bool priming;
	bool has_stream;
	uint32_t stream_id;
	uint32_t next_sequence;
	int last_packet_frames;
	float decoded[MOST_DECODED_FRAMES];
};

static void tell(uint8_t kind)
{
	send(LINK_FD, &kind, 1, MSG_DONTWAIT | MSG_NOSIGNAL);
}

static void report_latency(struct node *node)
{
	uint8_t pod[POD_BYTES];
	struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(pod, sizeof(pod));
	struct spa_latency_info latency = SPA_LATENCY_INFO(
		node->mode == SPEAKER ? SPA_DIRECTION_INPUT : SPA_DIRECTION_OUTPUT,
		.min_ns = node->latency_ns, .max_ns = node->latency_ns);
	const struct spa_pod *params[1];
	params[0] = spa_latency_build(&builder, SPA_PARAM_Latency, &latency);
	pw_stream_update_params(node->stream, params, 1);
}

static void start_sounding(struct node *node)
{
	opus_encoder_ctl(node->encoder, OPUS_RESET_STATE);
	node->staged_frames = 0;
	node->sounding = true;
	tell(TOLD_SOUNDING);
}

static void stop_sounding(struct node *node)
{
	if (!node->sounding)
		return;
	node->sounding = false;
	node->staged_frames = 0;
	tell(TOLD_QUIET);
}

static void send_packet(struct node *node)
{
	uint8_t message[MOST_MESSAGE_BYTES];
	int64_t heard_at = node->staged_at - (int64_t)node->lookahead_frames * NS_PER_SECOND / RATE;
	uint64_t heard_at_le = htole64((uint64_t)heard_at);
	message[0] = TOLD_PACKET;
	memcpy(&message[1], &heard_at_le, sizeof(heard_at_le));
	opus_int32 length = opus_encode_float(node->encoder, node->staged, PACKET_FRAMES,
					      &message[9], MOST_OPUS_BYTES);
	if (length > 0)
		send(LINK_FD, message, 9 + (size_t)length, MSG_DONTWAIT | MSG_NOSIGNAL);
}

static void take_sound(struct node *node, const float *samples, uint32_t frames, int64_t now)
{
	for (uint32_t i = 0; i < frames; i++) {
		const float *frame = &samples[i * SPEAKER_CHANNELS];
		bool silent = frame[0] == 0.0f && frame[1] == 0.0f;
		node->silent_frames = silent ? node->silent_frames + 1 : 0;
		if (!node->sounding) {
			if (silent)
				continue;
			start_sounding(node);
		} else if (node->silent_frames >= QUIET_FRAMES) {
			stop_sounding(node);
			continue;
		}
		if (node->staged_frames == 0)
			node->staged_at = now + (int64_t)i * NS_PER_SECOND / RATE;
		memcpy(&node->staged[node->staged_frames * SPEAKER_CHANNELS], frame,
		       sizeof(float) * SPEAKER_CHANNELS);
		if (++node->staged_frames == PACKET_FRAMES) {
			send_packet(node);
			node->staged_frames = 0;
		}
	}
}

static void on_speaker_process(void *data)
{
	struct node *node = data;
	struct pw_buffer *buffer = pw_stream_dequeue_buffer(node->stream);
	if (buffer == NULL)
		return;
	struct spa_data *block = &buffer->buffer->datas[0];
	if (block->data != NULL && block->chunk != NULL) {
		uint32_t offset = SPA_MIN(block->chunk->offset, block->maxsize);
		uint32_t bytes = SPA_MIN(block->chunk->size, block->maxsize - offset);
		struct pw_time time;
		pw_stream_get_time_n(node->stream, &time, sizeof(time));
		take_sound(node, SPA_PTROFF(block->data, offset, const float),
			   bytes / (sizeof(float) * SPEAKER_CHANNELS), time.now);
	}
	pw_stream_queue_buffer(node->stream, buffer);
}

static void keep_frames(struct node *node, const float *frames, uint32_t count)
{
	uint32_t index;
	int32_t filled = spa_ringbuffer_get_write_index(&node->ring, &index);
	if (filled < 0 || (uint32_t)filled + count > RING_FRAMES)
		return;
	spa_ringbuffer_write_data(&node->ring, node->ring_samples, sizeof(node->ring_samples),
				  (index & RING_MASK) * sizeof(float), frames, count * sizeof(float));
	spa_ringbuffer_write_update(&node->ring, index + count);
}

static void decode_into_ring(struct node *node, const uint8_t *opus, int32_t length)
{
	int frames = opus_decode_float(node->decoder, opus, length, node->decoded,
				       opus == NULL ? node->last_packet_frames : MOST_DECODED_FRAMES, 0);
	if (frames <= 0)
		return;
	if (opus != NULL)
		node->last_packet_frames = frames;
	keep_frames(node, node->decoded, (uint32_t)frames);
}

static void take_packet(struct node *node, const uint8_t *message, size_t length)
{
	uint32_t stream_le, sequence_le;
	if (length < 9)
		return;
	memcpy(&stream_le, &message[1], sizeof(stream_le));
	memcpy(&sequence_le, &message[5], sizeof(sequence_le));
	uint32_t stream = le32toh(stream_le);
	uint32_t sequence = le32toh(sequence_le);
	if (!node->has_stream || stream != node->stream_id) {
		opus_decoder_ctl(node->decoder, OPUS_RESET_STATE);
		node->has_stream = true;
		node->stream_id = stream;
		node->next_sequence = sequence;
		node->last_packet_frames = PACKET_FRAMES;
	}
	uint32_t lost = sequence - node->next_sequence;
	if (lost > INT32_MAX)
		return;
	if (lost <= MOST_LOST_PACKETS)
		for (uint32_t i = 0; i < lost; i++)
			decode_into_ring(node, NULL, 0);
	decode_into_ring(node, &message[9], (int32_t)(length - 9));
	node->next_sequence = sequence + 1;
}

static void output_silence(float *samples, uint32_t frames)
{
	memset(samples, 0, frames * sizeof(float));
}

static void follow_fill(struct node *node, uint32_t avail, uint32_t period)
{
	double error = (double)avail - (double)node->target_frames;
	error = SPA_CLAMP(error, -(double)period, (double)period);
	pw_stream_set_rate(node->stream, spa_dll_update(&node->dll, error));
}

static void start_following(struct node *node)
{
	spa_dll_init(&node->dll);
	spa_dll_set_bw(&node->dll, SPA_DLL_BW_MIN, DLL_PERIOD_FRAMES, RATE);
}

static void fill_microphone(struct node *node, float *samples, uint32_t frames)
{
	uint32_t index;
	int32_t filled = spa_ringbuffer_get_read_index(&node->ring, &index);
	uint32_t avail = filled > 0 ? (uint32_t)filled : 0;
	uint32_t target = __atomic_load_n(&node->target_frames, __ATOMIC_RELAXED);
	if (node->priming && avail < target + frames) {
		output_silence(samples, frames);
		return;
	}
	node->priming = false;
	if (avail < frames) {
		start_following(node);
		node->priming = true;
		output_silence(samples, frames);
		return;
	}
	if (avail > target * EXCESS_TARGETS + frames) {
		index += avail - target - frames;
		avail = target + frames;
	}
	follow_fill(node, avail - frames, frames);
	spa_ringbuffer_read_data(&node->ring, node->ring_samples, sizeof(node->ring_samples),
				 (index & RING_MASK) * sizeof(float), samples, frames * sizeof(float));
	spa_ringbuffer_read_update(&node->ring, index + frames);
}

static void on_microphone_process(void *data)
{
	struct node *node = data;
	struct pw_buffer *buffer = pw_stream_dequeue_buffer(node->stream);
	if (buffer == NULL)
		return;
	struct spa_data *block = &buffer->buffer->datas[0];
	if (block->data != NULL) {
		uint32_t frames = block->maxsize / sizeof(float);
		if (buffer->requested > 0)
			frames = SPA_MIN(frames, (uint32_t)buffer->requested);
		fill_microphone(node, block->data, frames);
		block->chunk->offset = 0;
		block->chunk->stride = sizeof(float);
		block->chunk->size = frames * sizeof(float);
	}
	pw_stream_queue_buffer(node->stream, buffer);
}

static void on_state_changed(void *data, enum pw_stream_state old, enum pw_stream_state state,
			     const char *error)
{
	struct node *node = data;
	if (state == PW_STREAM_STATE_ERROR) {
		fprintf(stderr, "the node failed: %s\n", error ? error : "no reason given");
		pw_main_loop_quit(node->loop);
		return;
	}
	if (state == PW_STREAM_STATE_UNCONNECTED) {
		pw_main_loop_quit(node->loop);
		return;
	}
	if (old == PW_STREAM_STATE_CONNECTING) {
		report_latency(node);
		tell(TOLD_READY);
	}
	if (node->mode == SPEAKER) {
		if (state != PW_STREAM_STATE_STREAMING)
			stop_sounding(node);
		return;
	}
	if (state == PW_STREAM_STATE_STREAMING && old != PW_STREAM_STATE_STREAMING) {
		node->priming = true;
		tell(TOLD_RECORDING);
	} else if (state != PW_STREAM_STATE_STREAMING && old == PW_STREAM_STATE_STREAMING) {
		tell(TOLD_IDLE);
	}
}

static const struct pw_stream_events speaker_events = {
	PW_VERSION_STREAM_EVENTS,
	.state_changed = on_state_changed,
	.process = on_speaker_process,
};

static const struct pw_stream_events microphone_events = {
	PW_VERSION_STREAM_EVENTS,
	.state_changed = on_state_changed,
	.process = on_microphone_process,
};

static int64_t read_ns(const uint8_t *message)
{
	uint64_t value_le;
	memcpy(&value_le, &message[1], sizeof(value_le));
	return (int64_t)le64toh(value_le);
}

static void on_link(void *data, int fd, uint32_t mask)
{
	struct node *node = data;
	uint8_t message[MOST_MESSAGE_BYTES];
	if (mask & (SPA_IO_HUP | SPA_IO_ERR)) {
		pw_main_loop_quit(node->loop);
		return;
	}
	for (;;) {
		ssize_t length = recv(fd, message, sizeof(message), MSG_DONTWAIT);
		if (length == 0) {
			pw_main_loop_quit(node->loop);
			return;
		}
		if (length < 0)
			return;
		if (message[0] == TOLD_LATENCY && length == 9 && node->mode == SPEAKER) {
			node->latency_ns = read_ns(message);
			report_latency(node);
		} else if (message[0] == TOLD_TARGET && length == 9 && node->mode == MICROPHONE) {
			int64_t target_ns = read_ns(message);
			__atomic_store_n(&node->target_frames,
					 (uint32_t)(target_ns * RATE / NS_PER_SECOND), __ATOMIC_RELAXED);
			node->latency_ns = target_ns;
			report_latency(node);
		} else if (message[0] == TOLD_PACKET && node->mode == MICROPHONE) {
			take_packet(node, message, (size_t)length);
		}
	}
}

static void on_signal(void *data, int signal_number)
{
	(void)signal_number;
	struct node *node = data;
	pw_main_loop_quit(node->loop);
}

static struct pw_properties *node_properties(enum mode mode, const char *name,
					     const char *description, const char *device)
{
	return pw_properties_new(PW_KEY_MEDIA_TYPE, "Audio",
				 PW_KEY_MEDIA_CATEGORY, mode == SPEAKER ? "Playback" : "Capture",
				 PW_KEY_MEDIA_CLASS, mode == SPEAKER ? "Audio/Sink" : "Audio/Source",
				 PW_KEY_NODE_NAME, name,
				 PW_KEY_NODE_DESCRIPTION, description,
				 "mars-link.device", device,
				 "priority.session", "1",
				 "priority.driver", "1",
				 NULL);
}

static bool open_codec(struct node *node)
{
	int error = OPUS_OK;
	if (node->mode == MICROPHONE) {
		node->decoder = opus_decoder_create(RATE, 1, &error);
		return error == OPUS_OK;
	}
	node->encoder = opus_encoder_create(RATE, SPEAKER_CHANNELS,
					    OPUS_APPLICATION_RESTRICTED_LOWDELAY, &error);
	if (error != OPUS_OK)
		return false;
	opus_encoder_ctl(node->encoder, OPUS_SET_BITRATE(SPEAKER_BITRATE));
	opus_encoder_ctl(node->encoder, OPUS_GET_LOOKAHEAD(&node->lookahead_frames));
	return true;
}

static int connect_stream(struct node *node)
{
	uint8_t pod[POD_BYTES];
	struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(pod, sizeof(pod));
	struct spa_audio_info_raw info = {
		.format = SPA_AUDIO_FORMAT_F32,
		.rate = RATE,
		.channels = node->mode == SPEAKER ? SPEAKER_CHANNELS : 1,
	};
	if (node->mode == SPEAKER) {
		info.position[0] = SPA_AUDIO_CHANNEL_FL;
		info.position[1] = SPA_AUDIO_CHANNEL_FR;
	} else {
		info.position[0] = SPA_AUDIO_CHANNEL_MONO;
	}
	const struct spa_pod *params[1];
	params[0] = spa_format_audio_raw_build(&builder, SPA_PARAM_EnumFormat, &info);
	return pw_stream_connect(node->stream,
				 node->mode == SPEAKER ? PW_DIRECTION_INPUT : PW_DIRECTION_OUTPUT,
				 PW_ID_ANY, PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_RT_PROCESS,
				 params, 1);
}

static int run(struct node *node, const char *name, const char *description, const char *device)
{
	struct pw_loop *loop = pw_main_loop_get_loop(node->loop);
	pw_loop_add_signal(loop, SIGTERM, on_signal, node);
	pw_loop_add_signal(loop, SIGINT, on_signal, node);
	pw_loop_add_io(loop, LINK_FD, SPA_IO_IN | SPA_IO_HUP | SPA_IO_ERR, false, on_link, node);
	node->stream = pw_stream_new_simple(loop, name,
					    node_properties(node->mode, name, description, device),
					    node->mode == SPEAKER ? &speaker_events : &microphone_events,
					    node);
	if (node->stream == NULL) {
		fprintf(stderr, "PipeWire refused the node: %s\n", strerror(errno));
		return 1;
	}
	int connected = connect_stream(node);
	if (connected < 0) {
		fprintf(stderr, "the node did not connect: %s\n", spa_strerror(connected));
		return 1;
	}
	pw_main_loop_run(node->loop);
	pw_stream_destroy(node->stream);
	return 0;
}

int mars_link_audio_node(int argc, char **argv)
{
	static struct node node;
	if (argc != 5 || (strcmp(argv[1], "speaker") != 0 && strcmp(argv[1], "microphone") != 0)) {
		fprintf(stderr, "usage: %s speaker|microphone NAME DESCRIPTION DEVICE\n", argv[0]);
		return USAGE_EXIT;
	}
	prctl(PR_SET_PDEATHSIG, SIGTERM);
	if (getppid() == 1)
		return 1;
	node.mode = strcmp(argv[1], "speaker") == 0 ? SPEAKER : MICROPHONE;
	node.target_frames = (uint32_t)(DEFAULT_TARGET_NS * RATE / NS_PER_SECOND);
	node.latency_ns = DEFAULT_TARGET_NS;
	node.priming = true;
	spa_ringbuffer_init(&node.ring);
	start_following(&node);
	if (!open_codec(&node)) {
		fprintf(stderr, "no Opus codec\n");
		return 1;
	}
	pw_init(NULL, NULL);
	node.loop = pw_main_loop_new(NULL);
	if (node.loop == NULL) {
		fprintf(stderr, "no PipeWire loop\n");
		return 1;
	}
	int status = run(&node, argv[2], argv[3], argv[4]);
	pw_main_loop_destroy(node.loop);
	pw_deinit();
	return status;
}
