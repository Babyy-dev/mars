#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    vec2 boxCentre;
    vec2 boxHalf;
    float boxCorner;
};

layout(binding = 1) uniform sampler2D source;

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float cover = edgeCover(roundedBox(p, boxCentre, boxHalf, boxCorner));
    fragColor = texture(source, qt_TexCoord0) * cover * qt_Opacity;
}
