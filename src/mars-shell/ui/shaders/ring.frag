#version 440
#extension GL_GOOGLE_include_directive : require
#include "roundedbox.glsl"

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    float radius;
    float thickness;
    vec4 color;
};

float inside(vec2 p, vec2 origin, vec2 extent, float r)
{
    r = min(r, 0.5 * min(extent.x, extent.y));
    return edgeCover(roundedBox(p, origin + extent * 0.5, extent * 0.5, r));
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float outer = inside(p, vec2(0.0), size, radius);
    float inner = inside(p, vec2(thickness), size - 2.0 * thickness, max(radius - thickness, 0.0));
    fragColor = color * (outer - inner) * qt_Opacity;
}
