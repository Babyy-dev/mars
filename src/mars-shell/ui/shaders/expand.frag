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
    vec2 pageShift;
    vec2 ghostSize;
    float ghostOpacity;
};

layout(binding = 1) uniform sampler2D source;
layout(binding = 2) uniform sampler2D ghost;

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec4 page = texture(source, (p - floor(pageShift + 0.5)) / size);
    vec2 ghostHalf = ghostSize * 0.5;
    vec2 ghostCentre = boxCentre - boxHalf + ghostHalf;
    float ghostCover = edgeCover(circularBox(p, ghostCentre, ghostHalf, 0.0)) * ghostOpacity;
    vec2 ghostAt = (p - (boxCentre - boxHalf)) / max(ghostSize, vec2(1.0));
    vec4 picture = texture(ghost, ghostAt) * ghostCover;
    vec4 drawn = picture + page * (1.0 - picture.a);
    fragColor = drawn * edgeCover(circularBox(p, boxCentre, boxHalf, boxCorner)) * qt_Opacity;
}
