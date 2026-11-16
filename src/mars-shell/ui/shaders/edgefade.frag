#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float fade;
    float span;
    float fadeLeft;
};
layout(binding = 1) uniform sampler2D source;

void main()
{
    float x = qt_TexCoord0.x * span;
    float edge = min(0.5 * span, fade);
    float l = mix(1.0, clamp(x / edge, 0.0, 1.0), clamp(fadeLeft, 0.0, 1.0));
    float r = clamp((span - x) / edge, 0.0, 1.0);
    fragColor = texture(source, qt_TexCoord0) * (l * r * qt_Opacity);
}
