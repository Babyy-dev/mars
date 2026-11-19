#include "denoise.h"

#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

#define FRACTION_BITS 4
#define ONE 32767
#define OLDEST 7
#define LEAST_WEIGHT (ONE / (OLDEST + 1))
#define BLOCKS_ACROSS 16
#define BLOCKS_DOWN 9
#define FEWEST_BLOCKS 4
#define DARKEST_BLOCK 20
#define BRIGHTEST_BLOCK 245
#define SAMPLED_ROW_STEP 4
#define LUMA_SAMPLE_STEP 2
#define CHROMA_SAMPLE_STEP 3
#define SMOOTHING 4
#define QUIETEST_NOISE 8
#define NINTH 3641
#define STRENGTH_ONE 256
#define SEAM_LEAST (1 << (FRACTION_BITS - 1))
#define SEAM_EVERY 8
#define SEAM_ROW_STEP 8
#define SEAM_REACH 12
#define SEAM_MOST (4 << FRACTION_BITS)
#define SEAM_CONTENT (6 << FRACTION_BITS)

struct ramp {
	int low;
	int span;
	uint32_t scale;
};

struct denoiser {
	int width;
	int height;
	bool primed;
	int16_t *history_y;
	int16_t *history_uv;
	uint8_t *age;
	uint8_t *distance;
	int8_t *difference;
	int16_t *row_sum;
	uint16_t *weight;
	uint16_t *column;
	int16_t *across;
	uint8_t *still_y;
	uint8_t *still_uv;
	uint8_t *smooth_uv;
	int noise_y;
	int noise_uv;
	struct ramp spread;
	struct ramp drift;
	int clip_y;
	int clip_uv;
	int strength;
	int frames;
	int16_t *seam_y;
	int16_t *seam_uv;
	int16_t *seam_rows;
	int16_t *seam_sorted;
};

static inline int larger(int a, int b)
{
	return a > b ? a : b;
}

static inline int smaller(int a, int b)
{
	return a < b ? a : b;
}

static inline int clamp_int(int v, int low, int high)
{
	return smaller(larger(v, low), high);
}

static inline uint8_t byte(int v)
{
	return (uint8_t)clamp_int(v, 0, 255);
}

static inline int scaled(int a, int q15)
{
	return (a * q15 + (1 << 14)) >> 15;
}

static inline uint8_t rounded(int16_t history)
{
	return byte((history + (1 << (FRACTION_BITS - 1))) >> FRACTION_BITS);
}

static inline uint8_t blended(int original, int filtered, int strength)
{
	return byte(original + (((filtered - original) * strength + STRENGTH_ONE / 2) >> 8));
}

struct denoiser *denoiser_new(int width, int height)
{
	if (width < 16 || height < 16 || width % 2 || height % 2)
		return NULL;
	struct denoiser *d = calloc(1, sizeof(*d));
	if (!d)
		return NULL;
	size_t pixels = (size_t)width * height;
	d->width = width;
	d->height = height;
	d->history_y = malloc(pixels * sizeof(int16_t));
	d->history_uv = malloc(pixels / 2 * sizeof(int16_t));
	d->age = malloc(pixels);
	d->distance = malloc(pixels);
	d->difference = malloc(pixels);
	d->row_sum = malloc(pixels * sizeof(int16_t));
	d->weight = malloc(pixels * sizeof(uint16_t));
	d->column = malloc((size_t)width * sizeof(uint16_t));
	d->across = malloc((size_t)width * sizeof(int16_t));
	d->still_y = malloc(pixels);
	d->still_uv = malloc(pixels / 2);
	d->smooth_uv = malloc(pixels / 2);
	size_t seam_rows = (size_t)(height / SEAM_ROW_STEP + 1);
	d->seam_y = calloc((size_t)width, sizeof(int16_t));
	d->seam_uv = calloc((size_t)width, sizeof(int16_t));
	d->seam_rows = malloc(seam_rows * width * sizeof(int16_t));
	d->seam_sorted = malloc(seam_rows * sizeof(int16_t));
	if (!d->history_y || !d->history_uv || !d->age || !d->distance || !d->difference || !d->row_sum ||
	    !d->weight || !d->column || !d->across || !d->still_y || !d->still_uv || !d->smooth_uv ||
	    !d->seam_y || !d->seam_uv || !d->seam_rows || !d->seam_sorted) {
		denoiser_free(d);
		return NULL;
	}
	d->noise_y = 2 * 16;
	d->noise_uv = 16;
	return d;
}

void denoiser_free(struct denoiser *d)
{
	if (!d)
		return;
	free(d->history_y);
	free(d->history_uv);
	free(d->age);
	free(d->distance);
	free(d->difference);
	free(d->row_sum);
	free(d->weight);
	free(d->column);
	free(d->across);
	free(d->still_y);
	free(d->still_uv);
	free(d->smooth_uv);
	free(d->seam_y);
	free(d->seam_uv);
	free(d->seam_rows);
	free(d->seam_sorted);
	free(d);
}

void denoiser_forget(struct denoiser *d)
{
	d->primed = false;
}

double denoiser_noise(const struct denoiser *d)
{
	return d->noise_y * 1.75 / 16;
}

static void remember(struct denoiser *d, const struct nv12 *frame)
{
	int w = d->width;
	for (int y = 0; y < d->height; y++)
		for (int x = 0; x < w; x++)
			d->history_y[(size_t)y * w + x] = (int16_t)(frame->y[(size_t)y * frame->stride_y + x] << FRACTION_BITS);
	for (int y = 0; y < d->height / 2; y++)
		for (int x = 0; x < w; x++)
			d->history_uv[(size_t)y * w + x] =
				(int16_t)(frame->uv[(size_t)y * frame->stride_uv + x] << FRACTION_BITS);
	memset(d->age, 1, (size_t)w * d->height);
	d->primed = true;
}

static int median_x16(const uint16_t *bins, uint32_t count)
{
	uint32_t seen = 0, half = count / 2;
	for (int i = 0; i < 256; i++) {
		seen += bins[i];
		if (seen > half) {
			uint32_t below = seen - bins[i];
			return i * 16 + (int)((half - below) * 16 / bins[i]);
		}
	}
	return 255 * 16;
}

static int compare_ints(const void *a, const void *b)
{
	return *(const int *)a - *(const int *)b;
}

static int typical_change(const uint8_t *plane, int stride, const int16_t *history, int width, int height, int step)
{
	int medians[BLOCKS_ACROSS * BLOCKS_DOWN], found = 0;
	int block_width = width / BLOCKS_ACROSS, block_height = height / BLOCKS_DOWN;
	for (int by = 0; by < BLOCKS_DOWN; by++)
		for (int bx = 0; bx < BLOCKS_ACROSS; bx++) {
			uint16_t bins[256] = { 0 };
			uint32_t count = 0, sum = 0;
			for (int y = by * block_height + 1; y < (by + 1) * block_height - 1; y += SAMPLED_ROW_STEP)
				for (int x = bx * block_width + 1; x < (bx + 1) * block_width - 1; x += step) {
					int now = plane[(size_t)y * stride + x];
					int before = rounded(history[(size_t)y * width + x]);
					bins[abs(now - before)]++;
					sum += (uint32_t)now;
					count++;
				}
			if (count == 0)
				continue;
			uint32_t mean = sum / count;
			if (mean < DARKEST_BLOCK || mean > BRIGHTEST_BLOCK)
				continue;
			medians[found++] = median_x16(bins, count);
		}
	if (found < FEWEST_BLOCKS)
		return 0;
	qsort(medians, (size_t)found, sizeof(int), compare_ints);
	return medians[found / 2];
}

static struct ramp ramp_between(int low, int high)
{
	if (high <= low)
		high = low + 1;
	return (struct ramp){ .low = low, .span = high - low, .scale = ((uint32_t)(ONE - LEAST_WEIGHT) << 16) / (uint32_t)(high - low) };
}

static inline int along(const struct ramp *r, int measure)
{
	int over = clamp_int(measure - r->low, 0, r->span);
	return (int)(((uint32_t)over * r->scale) >> 16);
}

static void follow_noise(struct denoiser *d, const struct nv12 *frame)
{
	int luma = typical_change(frame->y, frame->stride_y, d->history_y, d->width, d->height, LUMA_SAMPLE_STEP);
	int chroma = typical_change(frame->uv, frame->stride_uv, d->history_uv, d->width, d->height / 2,
				    CHROMA_SAMPLE_STEP);
	d->noise_y += (luma - d->noise_y) / SMOOTHING;
	d->noise_uv += (chroma - d->noise_uv) / SMOOTHING;
	int median = larger(d->noise_y, QUIETEST_NOISE);
	int median_uv = larger(d->noise_uv, QUIETEST_NOISE);
	d->spread = ramp_between(median * 20 / 16, median * 32 / 16);
	d->drift = ramp_between(median * 26 / 16, median * 56 / 16);
	d->clip_y = clamp_int((median * 7 + 16) >> 5, 1, 64);
	d->clip_uv = clamp_int((median_uv * 21 + 32) >> 6, 1, 64);
}

static void measure_change(struct denoiser *d, const struct nv12 *frame)
{
	int w = d->width;
	for (int y = 0; y < d->height; y++) {
		const uint8_t *restrict now = frame->y + (size_t)y * frame->stride_y;
		const int16_t *restrict history = d->history_y + (size_t)y * w;
		uint8_t *restrict distance = d->distance + (size_t)y * w;
		int8_t *restrict difference = d->difference + (size_t)y * w;
		int16_t *restrict row_sum = d->row_sum + (size_t)y * w;
		for (int x = 0; x < w; x++) {
			int change = now[x] - rounded(history[x]);
			distance[x] = (uint8_t)abs(change);
			difference[x] = (int8_t)clamp_int(change, -128, 127);
		}
		for (int x = 2; x < w - 2; x++)
			row_sum[x] = (int16_t)(difference[x - 2] + difference[x - 1] + difference[x] + difference[x + 1] +
					       difference[x + 2]);
		for (int x = 0; x < w; x += x == 1 ? w - 3 : 1) {
			int sum = 0;
			for (int dx = -2; dx <= 2; dx++)
				sum += difference[clamp_int(x + dx, 0, w - 1)];
			row_sum[x] = (int16_t)sum;
		}
	}
}

static void add_three(int w, const uint8_t *restrict a, const uint8_t *restrict b, const uint8_t *restrict c,
		      uint16_t *restrict sum)
{
	for (int x = 0; x < w; x++)
		sum[x] = (uint16_t)(a[x] + b[x] + c[x]);
}

static void add_five(int w, const int16_t *restrict a, const int16_t *restrict b, const int16_t *restrict c,
		     const int16_t *restrict e, const int16_t *restrict f, int16_t *restrict sum)
{
	for (int x = 0; x < w; x++)
		sum[x] = (int16_t)(a[x] + b[x] + c[x] + e[x] + f[x]);
}

static inline int motion_for(int spread, int drift, const struct ramp *spread_ramp, const struct ramp *drift_ramp)
{
	return LEAST_WEIGHT + larger(along(spread_ramp, spread), along(drift_ramp, abs(drift)));
}

static void weigh(int w, const uint16_t *restrict column, const int16_t *restrict across, struct ramp spread_ramp,
		  struct ramp drift_ramp, uint8_t *restrict age, uint16_t *restrict weight)
{
	int spread_low = spread_ramp.low, spread_span = spread_ramp.span, drift_low = drift_ramp.low,
	    drift_span = drift_ramp.span;
	uint32_t spread_scale = spread_ramp.scale, drift_scale = drift_ramp.scale;
	for (int x = 1; x < w - 1; x++) {
		uint32_t spread = (uint32_t)clamp_int(column[x - 1] + column[x] + column[x + 1] - spread_low, 0, spread_span);
		uint32_t drift = (uint32_t)clamp_int(abs(across[x]) - drift_low, 0, drift_span);
		weight[x] = (uint16_t)(LEAST_WEIGHT + (int)larger((int)((spread * spread_scale) >> 16), (int)((drift * drift_scale) >> 16)));
	}
	weight[0] = (uint16_t)motion_for(2 * column[0] + column[1], across[0], &spread_ramp, &drift_ramp);
	weight[w - 1] = (uint16_t)motion_for(column[w - 2] + 2 * column[w - 1], across[w - 1], &spread_ramp, &drift_ramp);
	for (int x = 0; x < w; x++) {
		int was = age[x], motion = weight[x];
		int young = (int)((float)ONE / (float)(was + 1));
		age[x] = (uint8_t)(motion > ONE / 2 ? 1 : smaller(was + 1, OLDEST));
		weight[x] = (uint16_t)larger(motion, young);
	}
}

static void follow(int w, const uint8_t *restrict now, const uint16_t *restrict weight, int16_t *restrict history,
		   uint8_t *restrict still)
{
	for (int x = 0; x < w; x++) {
		int next = history[x] + scaled((now[x] << FRACTION_BITS) - history[x], weight[x]);
		history[x] = (int16_t)next;
		still[x] = rounded((int16_t)next);
	}
}

static void average_luma(struct denoiser *d, const struct nv12 *frame)
{
	int w = d->width, h = d->height;
	for (int y = 0; y < h; y++) {
		const uint8_t *distance = d->distance;
		const int16_t *sums = d->row_sum;
		size_t row = (size_t)y * w;
		add_three(w, distance + (size_t)clamp_int(y - 1, 0, h - 1) * w, distance + row,
			  distance + (size_t)clamp_int(y + 1, 0, h - 1) * w, d->column);
		add_five(w, sums + (size_t)clamp_int(y - 2, 0, h - 1) * w, sums + (size_t)clamp_int(y - 1, 0, h - 1) * w,
			 sums + row, sums + (size_t)clamp_int(y + 1, 0, h - 1) * w,
			 sums + (size_t)clamp_int(y + 2, 0, h - 1) * w, d->across);
		weigh(w, d->column, d->across, d->spread, d->drift, d->age + row, d->weight + row);
		follow(w, frame->y + (size_t)y * frame->stride_y, d->weight + row, d->history_y + row, d->still_y + row);
	}
}

static inline int limited(int v, int clip)
{
	return clamp_int(v, -clip, clip);
}

static void smooth_luma(struct denoiser *d, struct nv12 *frame)
{
	int w = d->width, h = d->height, clip_y = d->clip_y, strength = d->strength;
	int floor = (clip_y + 3) >> 2;
	for (int y = 0; y < h; y++) {
		uint8_t *restrict out = frame->y + (size_t)y * frame->stride_y;
		const uint8_t *restrict still = d->still_y + (size_t)y * w;
		const uint16_t *restrict weight = d->weight + (size_t)y * w;
		if (y == 0 || y == h - 1) {
			for (int x = 0; x < w; x++)
				out[x] = blended(out[x], still[x], strength);
			continue;
		}
		const uint8_t *restrict above = still - w, *restrict below = still + w;
		out[0] = blended(out[0], still[0], strength);
		out[w - 1] = blended(out[w - 1], still[w - 1], strength);
		for (int x = 1; x < w - 1; x++) {
			int c = still[x];
			int clip = larger(scaled(clip_y, weight[x]), floor);
			int sum = limited(above[x - 1] - c, clip) + limited(above[x] - c, clip) +
				  limited(above[x + 1] - c, clip) + limited(still[x - 1] - c, clip) +
				  limited(still[x + 1] - c, clip) + limited(below[x - 1] - c, clip) +
				  limited(below[x] - c, clip) + limited(below[x + 1] - c, clip);
			out[x] = blended(out[x], byte(c + scaled(sum, NINTH)), strength);
		}
	}
}

static void average_chroma(struct denoiser *d, const struct nv12 *frame)
{
	int w = d->width;
	for (int cy = 0; cy < d->height / 2; cy++) {
		const uint8_t *restrict now = frame->uv + (size_t)cy * frame->stride_uv;
		const uint16_t *restrict top = d->weight + (size_t)(2 * cy) * w;
		const uint16_t *restrict bottom = top + w;
		int16_t *restrict history = d->history_uv + (size_t)cy * w;
		uint8_t *restrict still = d->still_uv + (size_t)cy * w;
		uint16_t *restrict pair_weight = d->column;
		for (int x = 0; x < w; x += 2) {
			uint16_t k = (uint16_t)larger(larger(top[x], top[x + 1]), larger(bottom[x], bottom[x + 1]));
			pair_weight[x] = k;
			pair_weight[x + 1] = k;
		}
		follow(w, now, pair_weight, history, still);
	}
}

static void smooth_chroma(struct denoiser *d, const uint8_t *from, uint8_t *to, int to_stride, int reach,
			  bool last)
{
	int w = d->width, rows = d->height / 2, across = 2 * reach, clip = d->clip_uv, strength = last ? d->strength : STRENGTH_ONE;
	for (int cy = 0; cy < rows; cy++) {
		const uint8_t *restrict here = from + (size_t)cy * w;
		uint8_t *restrict out = to + (size_t)cy * to_stride;
		if (cy < reach || cy >= rows - reach) {
			for (int x = 0; x < w; x++)
				out[x] = blended(out[x], here[x], strength);
			continue;
		}
		const uint8_t *restrict above = here - (size_t)reach * w;
		const uint8_t *restrict below = here + (size_t)reach * w;
		for (int x = 0; x < across; x++)
			out[x] = blended(out[x], here[x], strength);
		for (int x = w - across; x < w; x++)
			out[x] = blended(out[x], here[x], strength);
		for (int x = across; x < w - across; x++) {
			int c = here[x];
			int sum = limited(above[x - across] - c, clip) + limited(above[x] - c, clip) +
				  limited(above[x + across] - c, clip) + limited(here[x - across] - c, clip) +
				  limited(here[x + across] - c, clip) + limited(below[x - across] - c, clip) +
				  limited(below[x] - c, clip) + limited(below[x + across] - c, clip);
			out[x] = blended(out[x], byte(c + scaled(sum, NINTH)), strength);
		}
	}
}

static int compare_shorts(const void *a, const void *b)
{
	return *(const int16_t *)a - *(const int16_t *)b;
}

static void measure_seam(struct denoiser *d, const int16_t *history, int rows, int step, int16_t *seam)
{
	int w = d->width, reach = SEAM_REACH * step, sampled = 0;
	for (int y = SEAM_ROW_STEP / 2; y < rows; y += SEAM_ROW_STEP, sampled++) {
		const int16_t *row = history + (size_t)y * w;
		int16_t *high = d->seam_rows + (size_t)sampled * w;
		for (int x = 0; x < w; x++) {
			if (x < reach || x >= w - reach) {
				high[x] = 0;
				continue;
			}
			int sum = 0;
			for (int k = -SEAM_REACH; k <= SEAM_REACH; k++)
				sum += row[x + k * step];
			high[x] = (int16_t)clamp_int(row[x] - sum / (2 * SEAM_REACH + 1), -32767, 32767);
		}
	}
	for (int x = 0; x < w; x++) {
		for (int r = 0; r < sampled; r++)
			d->seam_sorted[r] = d->seam_rows[(size_t)r * w + x];
		qsort(d->seam_sorted, (size_t)sampled, sizeof(int16_t), compare_shorts);
		int median = sampled ? d->seam_sorted[sampled / 2] : 0;
		if (abs(median) > SEAM_CONTENT || abs(median) < SEAM_LEAST)
			median = 0;
		median = clamp_int(median, -SEAM_MOST, SEAM_MOST);
		seam[x] = (int16_t)(seam[x] + (median - seam[x]) / 4);
	}
}

static void remove_seam(int w, int rows, uint8_t *plane, int stride, const int16_t *restrict seam)
{
	for (int y = 0; y < rows; y++) {
		uint8_t *restrict out = plane + (size_t)y * stride;
		for (int x = 0; x < w; x++)
			out[x] = byte(out[x] - ((seam[x] + (1 << (FRACTION_BITS - 1))) >> FRACTION_BITS));
	}
}

void denoiser_run(struct denoiser *d, struct nv12 *frame, double strength)
{
	if (frame->width != d->width || frame->height != d->height)
		return;
	if (strength <= 0) {
		d->primed = false;
		return;
	}
	if (!d->primed) {
		remember(d, frame);
		return;
	}
	d->strength = clamp_int((int)(strength * STRENGTH_ONE + 0.5), 0, STRENGTH_ONE);
	follow_noise(d, frame);
	measure_change(d, frame);
	average_luma(d, frame);
	smooth_luma(d, frame);
	average_chroma(d, frame);
	smooth_chroma(d, d->still_uv, d->smooth_uv, d->width, 1, false);
	smooth_chroma(d, d->smooth_uv, frame->uv, frame->stride_uv, 2, true);
	if (d->frames++ % SEAM_EVERY == 0) {
		measure_seam(d, d->history_y, d->height, 1, d->seam_y);
		measure_seam(d, d->history_uv, d->height / 2, 2, d->seam_uv);
	}
	remove_seam(d->width, d->height, frame->y, frame->stride_y, d->seam_y);
	remove_seam(d->width, d->height / 2, frame->uv, frame->stride_uv, d->seam_uv);
}
