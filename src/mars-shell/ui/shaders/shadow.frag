#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"
#include "erf.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 cardOrigin;
    vec2 cardSize;
    float radius;
    vec2 size;
    vec3 layer1;
    vec3 layer2;
};

float shadow(vec2 p, vec3 layer)
{
    float yOffset = layer.x;
    float blur = layer.y;
    float alpha = layer.z;
    if (alpha <= 0.0)
        return 0.0;
    float sigma = max(blur * 0.5, 0.5);
    vec2 center = cardOrigin + cardSize * 0.5 + vec2(0.0, yOffset);
    float d = roundedBox(p, center, cardSize * 0.5, radius);
    return alpha * blurredEdge(d, sigma);
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float a = 1.0 - (1.0 - shadow(p, layer1)) * (1.0 - shadow(p, layer2));
    float d = roundedBox(p, cardOrigin + cardSize * 0.5, cardSize * 0.5, radius);
    float inside = screenEdgeCover(d);
    fragColor = vec4(0.0, 0.0, 0.0, a * (1.0 - inside) * qt_Opacity);
}
