#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    vec4 green;
    vec4 teal;
    vec4 deep;
    vec4 red;
    vec4 purple;
    vec4 yellow;
};

const float DRIFT = 0.025;
const float MID_STOP = 0.45;

vec4 blob(vec2 uv, int i, vec4 place, vec4 c, float strength)
{
    float fi = float(i);
    vec2 centre = place.xy + DRIFT * vec2(sin(time * 0.45 + fi * 1.7), cos(time * 0.38 + fi * 2.3));
    float d = length((uv - centre) / place.zw);
    float a = d < 0.5 ? mix(1.0, MID_STOP, d / 0.5) : mix(MID_STOP, 0.0, clamp((d - 0.5) / 0.5, 0.0, 1.0));
    a *= strength * c.a;
    return vec4(c.rgb * a, a);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    vec4 o = vec4(0.0);
    vec4 l;
    l = blob(uv, 0, vec4(0.50, 1.10, 0.80, 0.55), green, 0.50); o = l + o * (1.0 - l.a);
    l = blob(uv, 1, vec4(0.06, 0.98, 0.45, 0.45), teal, 0.45); o = l + o * (1.0 - l.a);
    l = blob(uv, 2, vec4(0.00, 0.10, 0.48, 0.50), deep, 0.50); o = l + o * (1.0 - l.a);
    l = blob(uv, 3, vec4(1.00, 0.00, 0.48, 0.45), red, 0.45); o = l + o * (1.0 - l.a);
    l = blob(uv, 4, vec4(0.70, -0.05, 0.30, 0.30), purple, 0.30); o = l + o * (1.0 - l.a);
    l = blob(uv, 5, vec4(1.02, 0.60, 0.25, 0.35), yellow, 0.22); o = l + o * (1.0 - l.a);
    fragColor = o * qt_Opacity;
}
