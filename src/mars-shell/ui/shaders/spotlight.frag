#version 440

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

float roundedBox(vec2 p, vec2 center, vec2 half_, float r)
{
    vec2 q = abs(p - center) - half_ + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float erfAbramowitzStegun(float x)
{
    float s = sign(x);
    x = abs(x);
    float t = 1.0 / (1.0 + 0.3275911 * x);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-x * x);
    return s * y;
}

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
    float inside = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0);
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
