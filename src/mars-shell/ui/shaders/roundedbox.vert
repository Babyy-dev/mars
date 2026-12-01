#version 440

layout(location = 0) in vec4 qt_VertexPosition;
layout(location = 1) in vec2 boxPosition;
layout(location = 2) in vec2 boxHalfSize;
layout(location = 3) in vec4 boxRadii;
layout(location = 4) in vec4 boxFill;
layout(location = 5) in vec4 boxBorder;
layout(location = 6) in float boxBorderWidth;

layout(location = 0) out vec2 local;
layout(location = 1) out vec2 halfSize;
layout(location = 2) out vec4 radii;
layout(location = 3) out vec4 fill;
layout(location = 4) out vec4 border;
layout(location = 5) out float borderWidth;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
};

void main()
{
    local = boxPosition;
    halfSize = boxHalfSize;
    radii = boxRadii;
    fill = boxFill;
    border = boxBorder;
    borderWidth = boxBorderWidth;
    gl_Position = qt_Matrix * qt_VertexPosition;
}
