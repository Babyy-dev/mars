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

vec4 layer(vec2 p, vec4 c, vec4 s)
{
    if (c.a <= 0.0)
        return vec4(0.0);
    float sigma = max(s.w * 0.5, 0.5);
    vec2 half_ = boxSize * 0.5 + s.z;
    float d = roundedBox(p, boxOrigin + boxSize * 0.5 + s.xy, half_, min(radius + s.z, min(half_.x, half_.y)));
    return c * blurredEdge(d, sigma);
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
    float inside = screenEdgeCover(d);
    fragColor = o * (1.0 - inside) * qt_Opacity;
}
