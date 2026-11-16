#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 texelStep;
    float sigma;
};

layout(binding = 1) uniform sampler2D source;

void main()
{
    int reach = int(ceil(sigma * 3.0));
    vec4 sum = vec4(0.0);
    float total = 0.0;
    for (int i = -reach; i <= reach; ++i) {
        float weight = exp(-0.5 * float(i * i) / (sigma * sigma));
        sum += texture(source, qt_TexCoord0 + texelStep * float(i)) * weight;
        total += weight;
    }
    fragColor = sum / total * qt_Opacity;
}
