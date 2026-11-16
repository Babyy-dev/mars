#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    vec2 boxOrigin;
    vec2 boxSize;
    float radius;
    vec4 color1;
    vec4 shape1;
    vec4 color2;
    vec4 shape2;
    vec4 color3;
    vec4 shape3;
};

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

vec4 layer(vec2 p, vec4 c, vec4 s)
{
    if (c.a <= 0.0)
        return vec4(0.0);
    float sigma = max(s.w * 0.5, 0.5);
    vec2 half_ = boxSize * 0.5 + s.z;
    float d = roundedBox(p, boxOrigin + boxSize * 0.5 + s.xy, half_, min(radius + s.z, min(half_.x, half_.y)));
    return c * (0.5 * (1.0 - erfAbramowitzStegun(d / (sigma * 1.41421356))));
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec4 o = layer(p, color1, shape1);
    vec4 l2 = layer(p, color2, shape2);
    o = l2 + o * (1.0 - l2.a);
    vec4 l3 = layer(p, color3, shape3);
    o = l3 + o * (1.0 - l3.a);
    float d = roundedBox(p, boxOrigin + boxSize * 0.5, boxSize * 0.5, radius);
    float inside = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0);
    fragColor = o * (1.0 - inside) * qt_Opacity;
}
