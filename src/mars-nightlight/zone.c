#include "zone.h"

#include <stdio.h>
#include <string.h>

#define MAX_LINK_HOPS 8
#define ZONE_NAME_MAX 128

bool zone_from_link(const char *target, char *zone, size_t size) {
    const char *marker = "zoneinfo/";
    const char *name = NULL;
    for (const char *at = strstr(target, marker); at; at = strstr(at + 1, marker))
        name = at + strlen(marker);
    if (!name || !*name)
        return false;
    if (strncmp(name, "posix/", 6) == 0)
        name += 6;
    else if (strncmp(name, "right/", 6) == 0)
        name += 6;
    if (!*name || strlen(name) >= size)
        return false;
    strcpy(zone, name);
    return true;
}

static bool parse_part(const char *text, int len, int degree_digits, double *out) {
    if (len != 1 + degree_digits + 2 && len != 1 + degree_digits + 4)
        return false;
    double value = 0.0, scale = 1.0;
    int at = 1;
    for (int part = 0; at < len; part++) {
        int digits = part == 0 ? degree_digits : 2, number = 0;
        for (int i = 0; i < digits; i++, at++) {
            if (text[at] < '0' || text[at] > '9')
                return false;
            number = number * 10 + (text[at] - '0');
        }
        value += number / scale;
        scale *= 60.0;
    }
    *out = text[0] == '-' ? -value : value;
    return true;
}

static bool parse_coordinates(const char *text, double *latitude, double *longitude) {
    if (text[0] != '+' && text[0] != '-')
        return false;
    int split = 1 + (int)strcspn(text + 1, "+-");
    int total = (int)strlen(text);
    return split < total && parse_part(text, split, 2, latitude) &&
           parse_part(text + split, total - split, 3, longitude);
}

static bool table_point(const char *path, const char *zone, bool *shared, double *latitude, double *longitude) {
    FILE *f = fopen(path, "r");
    if (!f)
        return false;
    char line[512];
    bool found = false;
    while (!found && fgets(line, sizeof line, f)) {
        if (line[0] == '#')
            continue;
        line[strcspn(line, "\r\n")] = '\0';
        char *save = NULL;
        char *codes = strtok_r(line, "\t", &save);
        char *coordinates = codes ? strtok_r(NULL, "\t", &save) : NULL;
        char *name = coordinates ? strtok_r(NULL, "\t", &save) : NULL;
        found = name && strcmp(name, zone) == 0 && parse_coordinates(coordinates, latitude, longitude);
        if (found && shared)
            *shared = strchr(codes, ',') != NULL;
    }
    fclose(f);
    return found;
}

static bool link_target(const char *path, const char *zone, char *target, size_t size) {
    FILE *f = fopen(path, "r");
    if (!f)
        return false;
    char line[512];
    bool found = false;
    while (!found && fgets(line, sizeof line, f)) {
        if (line[0] != 'L' || line[1] != ' ')
            continue;
        char *save = NULL;
        strtok_r(line, " \t\r\n", &save);
        char *to = strtok_r(NULL, " \t\r\n", &save);
        char *name = to ? strtok_r(NULL, " \t\r\n", &save) : NULL;
        if (name && strcmp(name, zone) == 0 && strlen(to) < size) {
            strcpy(target, to);
            found = true;
        }
    }
    fclose(f);
    return found;
}

static bool table_in(const char *zoneinfo, const char *table, const char *zone, bool *shared, double *latitude,
                     double *longitude) {
    char path[512];
    snprintf(path, sizeof path, "%s/%s", zoneinfo, table);
    return table_point(path, zone, shared, latitude, longitude);
}

bool zone_point(const char *zoneinfo, const char *zone, double *latitude, double *longitude) {
    char name[ZONE_NAME_MAX], path[512];
    if (strlen(zone) >= sizeof name)
        return false;
    if (table_in(zoneinfo, "zone.tab", zone, NULL, latitude, longitude) ||
        table_in(zoneinfo, "zone1970.tab", zone, NULL, latitude, longitude))
        return true;
    strcpy(name, zone);
    snprintf(path, sizeof path, "%s/tzdata.zi", zoneinfo);
    int hops = 0;
    for (char next[ZONE_NAME_MAX]; link_target(path, name, next, sizeof next); hops++) {
        if (hops == MAX_LINK_HOPS)
            return false;
        strcpy(name, next);
    }
    if (hops == 0)
        return false;
    bool shared = false;
    if (table_in(zoneinfo, "zone1970.tab", name, &shared, latitude, longitude))
        return !shared;
    return table_in(zoneinfo, "zone.tab", name, NULL, latitude, longitude);
}
