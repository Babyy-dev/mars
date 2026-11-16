#version 440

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
    vec2 q = abs(p - origin - extent * 0.5) - (extent * 0.5 - vec2(r));
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    return clamp(0.5 - d, 0.0, 1.0);
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float outer = inside(p, vec2(0.0), size, radius);
    float inner = inside(p, vec2(thickness), size - 2.0 * thickness, max(radius - thickness, 0.0));
    fragColor = color * (outer - inner) * qt_Opacity;
}
