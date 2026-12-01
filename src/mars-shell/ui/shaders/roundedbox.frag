#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 local;
layout(location = 1) in vec2 halfSize;
layout(location = 2) in vec4 radii;
layout(location = 3) in vec4 fill;
layout(location = 4) in vec4 border;
layout(location = 5) in float borderWidth;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
};

float quadrantRadius()
{
    vec2 side = local.x < 0.0 ? radii.xw : radii.yz;
    return local.y < 0.0 ? side.x : side.y;
}

void main()
{
    float fromEdge = roundedBox(local, vec2(0.0), halfSize, quadrantRadius());
    float cover = edgeCover(fromEdge);
    float inner = edgeCover(fromEdge + borderWidth);
    fragColor = (fill * inner + border * (cover - inner)) * qt_Opacity;
}
