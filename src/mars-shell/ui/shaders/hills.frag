#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    float lineY;
    float span;
    float reach;
    float rise;
    float time;
    vec4 levels;
    float lastLevel;
    vec4 color1;
    vec4 color2;
    vec4 color3;
};

const float PI = 3.14159265;
const float DRIFT = 0.07;
const vec3 HILLS[5] = vec3[5](vec3(0.50, 0.13, 0.31), vec3(0.34, 0.10, 0.43), vec3(0.65, 0.10, 0.37),
                              vec3(0.22, 0.08, 0.53), vec3(0.79, 0.08, 0.47));

float levelOf(int band)
{
    return band < 4 ? levels[band] : lastLevel;
}

vec4 colorOf(int band)
{
    int shade = band - (band / 3) * 3;
    return shade == 0 ? color1 : shade == 1 ? color2 : color3;
}

void main()
{
    vec2 p = qt_TexCoord0 * size;
    vec4 o = vec4(0.0);
    if (span >= 2.0 && p.x <= span && p.y <= lineY + 0.5) {
        float taper = pow(max(0.0, sin(PI * p.x / span)), 1.2);
        for (int band = 0; band < 5; ++band) {
            float level = levelOf(band);
            if (level < 1e-3)
                continue;
            vec3 hill = HILLS[band];
            float centre = (hill.x + DRIFT * sin(time * hill.z + float(band) * 1.7)) * span;
            float sd = hill.y * reach * (1.0 + 0.15 * sin(time * hill.z * 1.3 + float(band)));
            float u = (p.x - centre) / sd;
            float top = lineY - level * rise * exp(-0.5 * u * u) * taper;
            float cover = clamp(p.y - top + 0.5, 0.0, 1.0) * step(top, lineY - 0.01);
            vec4 c = colorOf(band) * cover;
            o = c + o * (1.0 - c.a);
        }
    }
    fragColor = o * qt_Opacity;
}
