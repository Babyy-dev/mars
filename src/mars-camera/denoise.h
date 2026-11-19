#ifndef MARS_CAMERA_DENOISE_H
#define MARS_CAMERA_DENOISE_H

#include <stdint.h>

struct nv12 {
	uint8_t *y;
	uint8_t *uv;
	int width;
	int height;
	int stride_y;
	int stride_uv;
};

struct denoiser;

struct denoiser *denoiser_new(int width, int height);
void denoiser_free(struct denoiser *d);
void denoiser_forget(struct denoiser *d);
void denoiser_run(struct denoiser *d, struct nv12 *frame, double strength);
double denoiser_noise(const struct denoiser *d);

#endif
