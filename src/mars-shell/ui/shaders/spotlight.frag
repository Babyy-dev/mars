#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"
#include "erf.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    vec4 hole;
    float radius;
    vec4 shade;
    float aura;
    float spin;
    vec4 aura0;
    vec4 aura1;
    vec4 aura2;
    vec4 aura3;
    vec4 aura4;
    vec4 aura5;
    vec4 aura6;
};

const float RING_OUT = 4.0;
const float RING_HALF = 15.0;
const float RING_SIGMA = 13.0;
const float AURA_ALPHA = 0.95;

vec4 between(vec4 a, vec4 b, float from, float to, float t)
{
    return mix(a, b, clamp((t - from) / (to - from), 0.0, 1.0));
}

vec4 conic(float t)
{
    if (t < 0.12) return between(aura0, aura1, 0.0, 0.12, t);
    if (t < 0.25) return between(aura1, aura2, 0.12, 0.25, t);
    if (t < 0.42) return between(aura2, aura3, 0.25, 0.42, t);
    if (t < 0.58) return between(aura3, aura4, 0.42, 0.58, t);
    if (t < 0.75) return between(aura4, aura5, 0.58, 0.75, t);
    if (t < 0.9) return between(aura5, aura6, 0.75, 0.9, t);
    return between(aura6, aura0, 0.9, 1.0, t);
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec2 centre = hole.xy + hole.zw * 0.5;
    float r = min(radius, min(hole.z, hole.w) * 0.5);
    float d = roundedBox(p, centre, hole.zw * 0.5, r);
    float inside = screenEdgeCover(d);
    vec4 o = shade;
    if (aura > 0.0) {
        float ring = roundedBox(p, centre, hole.zw * 0.5 + RING_OUT, r + RING_OUT);
        float k = RING_SIGMA * 1.41421356;
        float glow = 0.5 * (erfAbramowitzStegun((ring + RING_HALF) / k) - erfAbramowitzStegun((ring - RING_HALF) / k));
        vec2 v = p - centre;
        float angle = degrees(atan(v.x, -v.y)) - spin;
        vec4 c = conic(fract(angle / 360.0));
        float a = glow * AURA_ALPHA * aura * c.a;
        o = vec4(c.rgb * a, a) + o * (1.0 - a);
    }
    fragColor = o * (1.0 - inside) * qt_Opacity;
}
