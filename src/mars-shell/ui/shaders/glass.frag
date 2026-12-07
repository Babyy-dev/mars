#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    float boxX;
    float boxWidth;
    float radius;
    vec4 tint;
    vec4 edge;
    vec4 light;
    float hairline;
    float rim;
    float rimFloor;
    float rimWidth;
    float sheen;
    float sheenDepth;
    float shade;
    float shadeWidth;
};

vec4 over(vec4 top, vec4 under)
{
    return top + under * (1.0 - top.a);
}

void main()
{
    vec2 box = vec2(boxWidth, size.y);
    vec2 p = qt_TexCoord0 * size - vec2(boxX, 0.0);
    float d = roundedBox(p, box * 0.5, box * 0.5, radius);
    float depth = -d;
    float down = clamp(p.y / max(box.y, 1.0), 0.0, 1.0);

    float sheenFade = 1.0 - smoothstep(0.0, sheenDepth, p.y);
    float shadeFade = (1.0 - smoothstep(0.0, shadeWidth, depth)) * mix(0.35, 1.0, down);
    float rimFade = (1.0 - smoothstep(hairline, hairline + rimWidth, depth)) * step(hairline * 0.5, depth);
    float rimStrength = rim * mix(1.0, rimFloor, pow(down, 0.6));
    float hairlineCover = clamp(hairline + 0.5 - depth, 0.0, 1.0);

    vec4 color = tint;
    color = over(light * (sheen * sheenFade * sheenFade), color);
    color = over(vec4(0.0, 0.0, 0.0, shade * shadeFade), color);
    color = over(light * (rimStrength * rimFade), color);
    color = over(edge * hairlineCover, color);

    float cover = edgeCover(d);
    fragColor = color * cover * qt_Opacity;
}
