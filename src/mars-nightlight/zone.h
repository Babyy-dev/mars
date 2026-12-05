#ifndef MARS_NIGHTLIGHT_ZONE_H
#define MARS_NIGHTLIGHT_ZONE_H

#include <stdbool.h>
#include <stddef.h>

bool zone_from_link(const char *target, char *zone, size_t size);
bool zone_point(const char *zoneinfo, const char *zone, double *latitude, double *longitude);

#endif
