#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float span;
    float leftFade;
    float rightFade;
    float leftAlpha;
    float rightAlpha;
};
layout(binding = 1) uniform sampler2D source;

void main()
{
    float x = qt_TexCoord0.x * span;
    float l = mix(leftAlpha, 1.0, clamp(x / max(leftFade, 1e-3), 0.0, 1.0));
    float r = mix(rightAlpha, 1.0, clamp((span - x) / max(rightFade, 1e-3), 0.0, 1.0));
    fragColor = texture(source, qt_TexCoord0) * (l * r * qt_Opacity);
}
