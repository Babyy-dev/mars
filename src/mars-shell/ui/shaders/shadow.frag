#version 440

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

float roundedBox(vec2 p, vec2 center, vec2 half_, float r)
{
    vec2 q = abs(p - center) - half_ + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float erfAbramowitzStegun(float x)
{
    float s = sign(x);
    x = abs(x);
    float t = 1.0 / (1.0 + 0.3275911 * x);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-x * x);
    return s * y;
}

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
    return alpha * 0.5 * (1.0 - erfAbramowitzStegun(d / (sigma * 1.41421356)));
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    float a = 1.0 - (1.0 - shadow(p, layer1)) * (1.0 - shadow(p, layer2));
    float d = roundedBox(p, cardOrigin + cardSize * 0.5, cardSize * 0.5, radius);
    float inside = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0);
    fragColor = vec4(0.0, 0.0, 0.0, a * (1.0 - inside) * qt_Opacity);
}
