#version 440

layout(location = 0) in vec2 texCoord;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float radius;
    float clipRadius;
    float taps;
    vec2 size;
    vec2 band;
    vec4 clipRect;
    vec4 tint;
    vec2 pixelStep;
    float split;
};

layout(binding = 1) uniform sampler2D source;

float inside(vec2 p, vec2 origin, vec2 extent, float r)
{
    vec2 q = abs(p - origin - extent * 0.5) - (extent * 0.5 - vec2(r));
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    return clamp(0.5 - d, 0.0, 1.0);
}

vec2 sampled(vec2 at)
{
    if (split < 0.0)
        return at;
    float lower = texCoord.x < split ? 0.0 : 1.0;
    return vec2(at.x, (clamp(at.y, 0.0, 1.0) + lower) * 0.5);
}

vec4 averaged()
{
    int n = int(taps);
    vec4 sum = vec4(0.0);
    for (int i = 0; i < n; ++i)
        for (int j = 0; j < n; ++j) {
            vec2 offset = (vec2(float(i), float(j)) + 0.5) / taps - 0.5;
            sum += texture(source, sampled(texCoord + offset * pixelStep));
        }
    return sum / (taps * taps);
}

void main()
{
    vec2 p = texCoord * size;
    float r = min(radius, 0.5 * min(size.x, size.y));
    float cr = min(clipRadius, 0.5 * min(clipRect.z, clipRect.w));
    float cover = inside(p, vec2(0.0), size, r) * inside(p, clipRect.xy, clipRect.zw, cr)
                * clamp(p.y - band.x + 0.5, 0.0, 1.0) * clamp(band.y - p.y + 0.5, 0.0, 1.0);
    vec4 color = taps > 1.0 ? averaged() : texture(source, sampled(texCoord));
    color = color * (1.0 - tint.a) + tint;
    fragColor = color * cover * qt_Opacity;
}
