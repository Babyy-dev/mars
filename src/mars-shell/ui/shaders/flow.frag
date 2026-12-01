#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    float radius;
    vec2 size;
    vec4 accent;
    vec4 green;
    vec4 bg;
    vec2 pointer;
    vec2 stir;
};

const float TAU = 6.28318531;
const float ORBIT_S = 6.0;
const float GLOW_PX = 34.0;
const float GLOW = 0.45;
const float STIR_REACH_PX = 80.0;
const float STIR_CARRY_S = 0.06;
const float STIR_MAX_PX = 60.0;

void main()
{
    float phase = TAU * time / ORBIT_S;
    vec2 p = qt_TexCoord0 * size;

    vec2 fromPointer = p - pointer;
    float reach = exp(-dot(fromPointer, fromPointer) / (2.0 * STIR_REACH_PX * STIR_REACH_PX));
    vec2 carry = stir * STIR_CARRY_S;
    carry *= min(1.0, STIR_MAX_PX / max(length(carry), 1e-3));
    vec2 q = p - reach * carry;
    vec2 uv = q / size;

    float f1 = 0.5 + 0.5 * sin(uv.x * 3.2 + phase + 1.3 * sin(uv.y * 2.4 - phase));
    float f2 = 0.5 + 0.5 * sin(uv.y * 3.6 - 2.0 * phase + uv.x * 2.2 + 0.8 * cos(uv.x * 1.7 + phase));
    vec3 col = mix(bg.rgb, accent.rgb, smoothstep(0.1, 0.9, f1));
    col = mix(col, green.rgb, 0.65 * smoothstep(0.2, 1.0, f2));

    vec2 orbit = size * 0.5 + vec2(cos(phase) * size.x * 0.34, sin(phase) * size.y * 0.30);
    vec2 away = q - orbit;
    float glow = exp(-dot(away, away) / (2.0 * GLOW_PX * GLOW_PX));
    col = mix(col, vec3(1.0), GLOW * glow);

    float d = roundedBox(p, size * 0.5, size * 0.5, radius);
    float a = screenEdgeCover(d) * qt_Opacity;
    fragColor = vec4(col * a, a);
}
