#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float span;
    float fade;
    float hold;
};
layout(binding = 1) uniform sampler2D source;

void main()
{
    float y = qt_TexCoord0.y * span;
    float edge = max(min(fade, 0.5 * span), 1e-3);
    float alpha = clamp((y - hold) / edge, 0.0, 1.0) * clamp((span - y) / edge, 0.0, 1.0);
    fragColor = texture(source, qt_TexCoord0) * (alpha * qt_Opacity);
}
