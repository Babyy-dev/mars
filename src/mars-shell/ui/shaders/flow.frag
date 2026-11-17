#version 440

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
};

const float TAU = 6.28318531;
const float ORBIT_S = 6.0;
const float GLOW_PX = 34.0;
const float GLOW = 0.45;

float roundedBox(vec2 p, vec2 centre, vec2 halfSize, float r)
{
    vec2 q = abs(p - centre) - halfSize + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main()
{
    float phase = TAU * time / ORBIT_S;
    vec2 uv = qt_TexCoord0;
    vec2 p = uv * size;

    float f1 = 0.5 + 0.5 * sin(uv.x * 3.2 + phase + 1.3 * sin(uv.y * 2.4 - phase));
    float f2 = 0.5 + 0.5 * sin(uv.y * 3.6 - 2.0 * phase + uv.x * 2.2 + 0.8 * cos(uv.x * 1.7 + phase));
    vec3 col = mix(bg.rgb, accent.rgb, smoothstep(0.1, 0.9, f1));
    col = mix(col, green.rgb, 0.65 * smoothstep(0.2, 1.0, f2));

    vec2 orbit = size * 0.5 + vec2(cos(phase) * size.x * 0.34, sin(phase) * size.y * 0.30);
    vec2 away = p - orbit;
    float glow = exp(-dot(away, away) / (2.0 * GLOW_PX * GLOW_PX));
    col = mix(col, vec3(1.0), GLOW * glow);

    float d = roundedBox(p, size * 0.5, size * 0.5, radius);
    float a = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0) * qt_Opacity;
    fragColor = vec4(col * a, a);
}
