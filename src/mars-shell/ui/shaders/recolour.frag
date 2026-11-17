#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float strength;
    float from;
    float radius;
    vec2 size;
    vec2 cropOrigin;
    vec2 cropSize;
};

layout(binding = 1) uniform sampler2D source;
layout(binding = 2) uniform sampler2D paletteStrip;

const int ROLES = 17;
const float SIGMA = 42.0 / 255.0;
const float NEAREST_PULL = 0.6;
const float LUMA_KEEP = 0.55;
const vec3 LUMA = vec3(0.299, 0.587, 0.114);

vec3 recoloured(vec3 c)
{
    float total = 0.0;
    vec3 weighted = vec3(0.0);
    float nearestDistance = 1e9;
    vec3 nearest = vec3(0.0);
    for (int i = 0; i < ROLES; ++i) {
        vec3 p = texture(paletteStrip, vec2((float(i) + 0.5) / float(ROLES), 0.5)).rgb;
        vec3 d = c - p;
        float distance2 = 3.0 * dot(LUMA, d * d);
        float w = exp(-distance2 / (2.0 * SIGMA * SIGMA));
        total += w;
        weighted += w * p;
        if (distance2 < nearestDistance) {
            nearestDistance = distance2;
            nearest = p;
        }
    }
    vec3 mapped = total > 0.0
        ? (weighted + NEAREST_PULL * total * nearest) / ((1.0 + NEAREST_PULL) * total)
        : nearest;
    mapped += LUMA_KEEP * (dot(LUMA, c) - dot(LUMA, mapped));
    return clamp(mix(c, mapped, strength), 0.0, 1.0);
}

float cover()
{
    vec2 p = qt_TexCoord0 * size;
    vec2 q = abs(p - size * 0.5) - (size * 0.5 - vec2(radius));
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    return clamp(0.5 - d, 0.0, 1.0);
}

void main()
{
    vec4 texel = texture(source, cropOrigin + qt_TexCoord0 * cropSize);
    float a = texel.a * cover() * qt_Opacity;
    if (texel.a <= 0.0 || a <= 0.0) {
        fragColor = vec4(0.0);
        return;
    }
    vec3 c = texel.rgb / texel.a;
    vec3 shown = strength > 0.0 && qt_TexCoord0.x >= from ? recoloured(c) : c;
    fragColor = vec4(shown * a, a);
}
