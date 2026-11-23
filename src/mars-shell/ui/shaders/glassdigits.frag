#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec4 wallRect;
    vec2 texel;
    vec2 band;
    float lens;
    float tint;
    vec3 sheen;
    float rimPx;
    vec3 rimLight;
    float solid;
    vec4 solidColor;
};

layout(binding = 1) uniform sampler2D mask;
layout(binding = 2) uniform sampler2D wall;

const float meltEdge = 0.44;

float coverAt(vec2 uv, float edge)
{
    float alpha = texture(mask, uv).a;
    return smoothstep(meltEdge - edge, meltEdge + edge, alpha);
}

float rim(vec2 uv, vec2 shift, float edge)
{
    return coverAt(uv, edge) * (1.0 - coverAt(uv - shift * texel * rimPx, edge));
}

vec4 over(vec4 top, vec4 under)
{
    return top + under * (1.0 - top.a);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float edge = max(fwidth(texture(mask, uv).a), 1e-3);
    float cover = coverAt(uv, edge);
    if (cover <= 0.0) {
        fragColor = vec4(0.0);
        return;
    }

    vec2 wallUv = wallRect.xy + (uv - 0.5) * wallRect.zw * (1.0 + lens) + 0.5 * wallRect.zw;
    vec4 color = vec4(texture(wall, wallUv).rgb, 1.0);
    color = over(vec4(vec3(tint), tint), color);

    float down = clamp((uv.y - band.x) / max(band.y - band.x, 1e-4), 0.0, 1.0);
    float sheenLevel = down < 0.45 ? mix(sheen.x, sheen.y, down / 0.45)
                                   : mix(sheen.y, sheen.z, (down - 0.45) / 0.55);
    color = over(vec4(vec3(sheenLevel), sheenLevel), color);

    float top = rim(uv, vec2(0.0, 1.0), edge) * rimLight.x;
    float left = rim(uv, vec2(1.4, 0.0), edge) * rimLight.y;
    float lower = rim(uv, vec2(-1.0, -0.8), edge) * rimLight.z;
    color = over(vec4(vec3(top), top), color);
    color = over(vec4(vec3(0.59, 0.88, 1.0) * left, left), color);
    color = over(vec4(vec3(lower), lower), color);

    color = mix(color, solidColor, solid);
    fragColor = color * cover * qt_Opacity;
}
