#ifndef MARS_NIGHTLIGHT_SUN_H
#define MARS_NIGHTLIGHT_SUN_H

#include <time.h>

struct date {
    int year;
    int month;
    int day;
};

enum sun_kind { SUN_NORMAL, SUN_POLAR_DAY, SUN_POLAR_NIGHT };

struct sun_day {
    enum sun_kind kind;
    time_t rise;
    time_t set;
};

long date_days(struct date d);
struct date date_of_days(long days);
struct date date_add(struct date d, int days);
struct sun_day sun_times(struct date d, double latitude, double longitude);

#endif
