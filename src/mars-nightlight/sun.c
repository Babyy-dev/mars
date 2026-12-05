#include "sun.h"

#include <math.h>

#define DAY_SECONDS 86400
#define HORIZON_DEGREES 90.833
#define REFINE_PASSES 2

static double radians(double degrees) {
    return degrees * M_PI / 180.0;
}

static double degrees(double radians) {
    return radians * 180.0 / M_PI;
}

long date_days(struct date d) {
    long y = d.month <= 2 ? d.year - 1 : d.year;
    long era = (y >= 0 ? y : y - 399) / 400;
    long year_of_era = y - era * 400;
    long day_of_year = (153 * (d.month + (d.month > 2 ? -3 : 9)) + 2) / 5 + d.day - 1;
    long day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    return era * 146097 + day_of_era - 719468;
}

struct date date_of_days(long days) {
    days += 719468;
    long era = (days >= 0 ? days : days - 146096) / 146097;
    long day_of_era = days - era * 146097;
    long year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    long day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    long mp = (5 * day_of_year + 2) / 153;
    int day = day_of_year - (153 * mp + 2) / 5 + 1;
    int month = mp < 10 ? mp + 3 : mp - 9;
    long year = year_of_era + era * 400 + (month <= 2);
    return (struct date){(int)year, month, day};
}

struct date date_add(struct date d, int days) {
    return date_of_days(date_days(d) + days);
}

struct solar {
    double declination;
    double equation_minutes;
};

static struct solar solar_at(double julian_day) {
    double jc = (julian_day - 2451545.0) / 36525.0;
    double mean_long = fmod(280.46646 + jc * (36000.76983 + jc * 0.0003032), 360.0);
    double anomaly = 357.52911 + jc * (35999.05029 - 0.0001537 * jc);
    double eccentricity = 0.016708634 - jc * (0.000042037 + 0.0000001267 * jc);
    double centre = sin(radians(anomaly)) * (1.914602 - jc * (0.004817 + 0.000014 * jc)) +
                    sin(radians(2 * anomaly)) * (0.019993 - 0.000101 * jc) + sin(radians(3 * anomaly)) * 0.000289;
    double omega = 125.04 - 1934.136 * jc;
    double apparent_long = mean_long + centre - 0.00569 - 0.00478 * sin(radians(omega));
    double mean_obliquity = 23.0 + (26.0 + (21.448 - jc * (46.815 + jc * (0.00059 - jc * 0.001813))) / 60.0) / 60.0;
    double obliquity = mean_obliquity + 0.00256 * cos(radians(omega));
    double y = tan(radians(obliquity / 2.0));
    y *= y;
    double l0 = radians(mean_long), m = radians(anomaly);
    double equation = y * sin(2 * l0) - 2 * eccentricity * sin(m) + 4 * eccentricity * y * sin(m) * cos(2 * l0) -
                      0.5 * y * y * sin(4 * l0) - 1.25 * eccentricity * eccentricity * sin(2 * m);
    return (struct solar){asin(sin(radians(obliquity)) * sin(radians(apparent_long))), 4.0 * degrees(equation)};
}

static double hour_angle_cos(double latitude, double declination) {
    double lat = radians(latitude);
    return cos(radians(HORIZON_DEGREES)) / (cos(lat) * cos(declination)) - tan(lat) * tan(declination);
}

static double event_minutes(double midnight_jd, double latitude, double longitude, double side) {
    double minutes = 720.0 - 4.0 * longitude;
    for (int pass = 0; pass < REFINE_PASSES; pass++) {
        struct solar s = solar_at(midnight_jd + minutes / 1440.0);
        double c = hour_angle_cos(latitude, s.declination);
        c = c < -1.0 ? -1.0 : c > 1.0 ? 1.0 : c;
        minutes = 720.0 - 4.0 * (longitude + side * degrees(acos(c))) - s.equation_minutes;
    }
    return minutes;
}

struct sun_day sun_times(struct date d, double latitude, double longitude) {
    time_t midnight = (time_t)date_days(d) * DAY_SECONDS;
    double midnight_jd = (double)midnight / DAY_SECONDS + 2440587.5;
    double noon_minutes = 720.0 - 4.0 * longitude;
    double c = hour_angle_cos(latitude, solar_at(midnight_jd + noon_minutes / 1440.0).declination);
    if (c > 1.0)
        return (struct sun_day){SUN_POLAR_NIGHT, 0, 0};
    if (c < -1.0)
        return (struct sun_day){SUN_POLAR_DAY, 0, 0};
    double rise = event_minutes(midnight_jd, latitude, longitude, 1.0);
    double set = event_minutes(midnight_jd, latitude, longitude, -1.0);
    return (struct sun_day){SUN_NORMAL, midnight + (time_t)lround(rise * 60.0), midnight + (time_t)lround(set * 60.0)};
}
