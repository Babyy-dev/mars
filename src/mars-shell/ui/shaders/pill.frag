#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec4 pill;
    vec2 size;
    vec4 fill;
    vec4 ink;
};
layout(binding = 1) uniform sampler2D source;

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec2 half_ = max(vec2(0.0), 0.5 * (pill.zw - pill.xy));
    float r = min(half_.x, half_.y);
    float d = roundedBox(p, 0.5 * (pill.xy + pill.zw), half_, r);
    float inside = screenEdgeCover(d);
    float a = texture(source, qt_TexCoord0).a;
    vec4 c = mix(fill, ink, a);
    fragColor = c * inside * qt_Opacity;
}
