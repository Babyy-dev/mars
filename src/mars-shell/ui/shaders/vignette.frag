#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 reach;
    vec2 center;
    float clear;
    float edge;
    float upper;
    float lower;
};

void main()
{
    vec2 uv = qt_TexCoord0;
    float spread = length((uv - center) / reach);
    float ring = smoothstep(clear, 1.0, spread) * edge;
    float shadeTop = mix(upper, 0.0, smoothstep(0.0, 0.22, uv.y));
    float shadeBottom = mix(0.0, lower, smoothstep(0.70, 1.0, uv.y));
    float shade = 1.0 - (1.0 - ring) * (1.0 - shadeTop) * (1.0 - shadeBottom);
    fragColor = vec4(0.0, 0.0, 0.0, shade) * qt_Opacity;
}
