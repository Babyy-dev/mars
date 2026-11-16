#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    vec4 box;
    vec4 color;
};

const float CORNER = 16.0;
const float ARM = 34.0;
const float ARM_SHARE = 2.5;
const float HALF_LINE = 2.25;

float toSegment(vec2 p, vec2 a, vec2 b)
{
    vec2 ab = b - a;
    float t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-4), 0.0, 1.0);
    return length(p - a - ab * t);
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec2 half_ = box.zw * 0.5;
    vec2 q = abs(p - box.xy - half_);
    float r = min(CORNER, min(half_.x, half_.y));
    float arm = max(r, min(ARM, min(box.z, box.w) / ARM_SHARE));
    vec2 c = half_ - r;
    float d = min(toSegment(q, vec2(half_.x - arm, half_.y), vec2(c.x, half_.y)),
                  toSegment(q, vec2(half_.x, c.y), vec2(half_.x, half_.y - arm)));
    if (q.x >= c.x && q.y >= c.y)
        d = min(d, abs(length(q - c) - r));
    float cover = clamp((HALF_LINE - d) / max(fwidth(d), 1e-4) + 0.5, 0.0, 1.0);
    fragColor = color * cover * qt_Opacity;
}
