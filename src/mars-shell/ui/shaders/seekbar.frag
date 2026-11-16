#version 440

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

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float half_ = thickness * 0.5;
    float line = clamp(0.5 - roundedBox(p, vec2(size.x * 0.5, lineY), vec2(size.x * 0.5 - overhang, half_), half_), 0.0, 1.0);
    float played = clamp(playhead - p.x + 0.5, 0.0, 1.0);
    vec4 o = mix(trackColor, fillColor, played) * line;
    if (knobRadius >= 0.5) {
        vec2 centre = vec2(playhead, lineY);
        float sigma = max(knobShadow.y * 0.5, 0.5);
        float ds = length(p - centre - vec2(0.0, knobShadow.x)) - knobRadius;
        float shade = knobShadow.z * 0.5 * (1.0 - erfAbramowitzStegun(ds / (sigma * 1.41421356)));
        o = vec4(0.0, 0.0, 0.0, shade) + o * (1.0 - shade);
        float knob = clamp(0.5 - (length(p - centre) - knobRadius), 0.0, 1.0);
        o = knobColor * knob + o * (1.0 - knobColor.a * knob);
    }
    fragColor = o * qt_Opacity;
}
