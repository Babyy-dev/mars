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
    float lineY;
    float thickness;
    float playhead;
    float knobRadius;
    vec4 trackColor;
    vec4 fillColor;
    vec4 knobColor;
    vec3 knobShadow;
    float overhang;
};

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float half_ = thickness * 0.5;
    float line = edgeCover(roundedBox(p, vec2(size.x * 0.5, lineY), vec2(size.x * 0.5 - overhang, half_), half_));
    float played = clamp(playhead - p.x + 0.5, 0.0, 1.0);
    vec4 o = mix(trackColor, fillColor, played) * line;
    if (knobRadius >= 0.5) {
        vec2 centre = vec2(playhead, lineY);
        float sigma = max(knobShadow.y * 0.5, 0.5);
        float ds = length(p - centre - vec2(0.0, knobShadow.x)) - knobRadius;
        float shade = knobShadow.z * blurredEdge(ds, sigma);
        o = vec4(0.0, 0.0, 0.0, shade) + o * (1.0 - shade);
        float knob = edgeCover(length(p - centre) - knobRadius);
        o = knobColor * knob + o * (1.0 - knobColor.a * knob);
    }
    fragColor = o * qt_Opacity;
}
