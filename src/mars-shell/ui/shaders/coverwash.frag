#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float dark;
    float saturation;
    float meanCap;
    float sigma;
    float soft;
};
layout(binding = 1) uniform sampler2D source;

const vec3 REC709 = vec3(0.2126, 0.7152, 0.0722);
const vec3 GREY = vec3(0.299, 0.587, 0.114);

vec3 richer(vec3 c)
{
    return clamp(mix(vec3(dot(c, GREY)), c, saturation), 0.0, 1.0);
}

const int REACH = 12;
const float SIGMAS_REACHED = 3.0;
const float SOURCE_LEVEL = 1.0;

vec3 blurred(vec2 uv)
{
    float step_ = SIGMAS_REACHED * sigma / float(REACH);
    vec3 sum = vec3(0.0);
    float weight = 0.0;
    for (int y = -REACH; y <= REACH; ++y) {
        for (int x = -REACH; x <= REACH; ++x) {
            vec2 offset = vec2(float(x), float(y)) * step_;
            float w = exp(-0.5 * dot(offset, offset) / (sigma * sigma));
            sum += textureLod(source, clamp(uv + offset, 0.0, 1.0), SOURCE_LEVEL).rgb * w;
            weight += w;
        }
    }
    return sum / weight;
}

void main()
{
    vec2 uv = qt_TexCoord0;
    vec3 c = richer(blurred(uv));
    float mean = dot(richer(textureLod(source, vec2(0.5), 16.0).rgb), REC709);
    if (dark > 0.5 && mean > meanCap)
        c *= meanCap / mean;
    else if (dark < 0.5 && mean < 1.0 - meanCap)
        c = 1.0 - (1.0 - c) * meanCap / (1.0 - mean);
    float alpha = 1.0;
    if (soft > 0.5) {
        float v = 362.0 * length(uv - 0.5);
        alpha = pow(clamp((181.0 - v) / 121.0, 0.0, 1.0), 1.5);
    }
    fragColor = vec4(c * alpha, alpha) * qt_Opacity;
}
