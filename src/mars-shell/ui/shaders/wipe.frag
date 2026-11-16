#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    float front;
    float edge;
    float litAlpha;
    float unlitAlpha;
    float glow;
    float glowRadius;
};
layout(binding = 1) uniform sampler2D source;

const int RING = 12;

vec4 blurred(vec2 uv)
{
    vec4 sum = texture(source, uv) * 2.0;
    float weight = 2.0;
    for (int i = 0; i < RING; ++i) {
        float angle = 6.2831853 * float(i) / float(RING);
        vec2 step_ = vec2(cos(angle), sin(angle)) * glowRadius / size;
        sum += texture(source, uv + step_ * 0.5) * 1.5;
        sum += texture(source, uv + step_);
        weight += 2.5;
    }
    return sum / weight;
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float lit = clamp((front - uv.x * size.x) / edge + 0.5, 0.0, 1.0);
    vec4 text = texture(source, uv) * mix(unlitAlpha, litAlpha, lit);
    if (glow > 0.0) {
        vec4 halo = blurred(uv) * (glow * lit);
        text = text + halo * (1.0 - text.a);
    }
    fragColor = text * qt_Opacity;
}
