// mars-glass: the lens shader and the draw of one surface's backdrop through it.
#include "lens.hpp"

#include <hyprland/src/config/ConfigValue.hpp>

#include <array>
#include <format>
#include <optional>
#include <string>

namespace mars_glass {

    namespace {

    const char* VERT = R"#(#version 300 es
uniform mat3 proj;
in vec2 pos;
in vec2 texcoord;
out vec2 v_texcoord;
void main() {
    gl_Position = vec4(proj * vec3(pos, 1.0), 1.0);
    v_texcoord = texcoord;
})#";

    // Box-local px, y down: p = v_texcoord * uSize. The backdrop is read at mix(uUV0, uUV1, p / uSize), and so is
    // uSharp, the same backdrop unblurred (uHasSharp), which the edge band bends.
    // Built twice, with MIRROR 0 and 1: see source().
    const char* FRAG = R"#(
precision highp float;
in vec2 v_texcoord;
uniform sampler2D uTex;
uniform sampler2D uSharp;
uniform float uHasSharp;
uniform vec2  uUV0, uUV1;
uniform vec2  uSize;
uniform vec2  uTopLeft;
uniform float uRadius, uPower;
uniform vec4  uOpen;
uniform float uScale, uAlpha;
uniform float uBend, uSpread, uLo, uHi, uSat, uRim, uEdge, uFocus, uTint;
uniform float uContrast, uBrightness, uVibrancy, uVibrancyDarkness;
uniform int   uPasses;
layout(location = 0) out vec4 fragColor;
#if MIRROR
layout(location = 1) out vec4 mirrorColor;
#endif

#define SMOOTHING_CONSTANT (3.1415926535897932384626433832795 / 5.34665792551)

// Hyprland's own rounded-corner cut (rounding.glsl), so the edge matches its plain blur
vec4 rounding(vec4 color) {
    vec2 pixCoord = vec2(gl_FragCoord);
    pixCoord -= uTopLeft + uSize * 0.5;
    pixCoord *= vec2(lessThan(pixCoord, vec2(0.0))) * -2.0 + 1.0;
    pixCoord -= uSize * 0.5 - uRadius;
    pixCoord += vec2(1.0, 1.0) / uSize;
    if (pixCoord.x + pixCoord.y > uRadius) {
        float dist = pow(pow(pixCoord.x, uPower) + pow(pixCoord.y, uPower), 1.0 / uPower);
        if (dist > uRadius + SMOOTHING_CONSTANT)
            discard;
        color *= 1.0 - smoothstep(0.0, 1.0, (dist - uRadius + SMOOTHING_CONSTANT) / (SMOOTHING_CONSTANT * 2.0));
    }
    return color;
}

#define OPEN_SIDE -1.0e6

// signed distance to the box's edge with corner radius `radius`, negative inside; corners follow the rounding power.
// An open side (uOpen: left, top, right, bottom) is not an edge: the distance to it is left out.
float edgeDistance(vec2 p, float radius) {
    vec2  h    = uSize * 0.5;
    float r    = min(radius, min(h.x, h.y));
    vec2  open = vec2(p.x < h.x ? uOpen.x : uOpen.z, p.y < h.y ? uOpen.y : uOpen.w);
    vec2  q    = mix(abs(p - h) - h + r, vec2(OPEN_SIDE), open);
    vec2  m = max(q, 0.0);
    return pow(pow(m.x, uPower) + pow(m.y, uPower), 1.0 / uPower) + min(max(q.x, q.y), 0.0) - r;
}

// the corners rounded at least as wide as the band, so the normal turns smoothly instead of creasing on the diagonal
vec2 outward(vec2 p, float width) {
    float r = max(uRadius, width);
    vec2  e = vec2(1.0, 0.0);
    return normalize(vec2(edgeDistance(p + e, r) - edgeDistance(p - e, r), edgeDistance(p + e.yx, r) - edgeDistance(p - e.yx, r)) + 1e-5);
}

vec2 uvAt(vec2 p) {
    return mix(uUV0, uUV1, p / uSize);
}

vec3 split(sampler2D tex, vec2 p, vec2 off) {
    return vec3(texture(tex, uvAt(p + off * uSpread)).r, texture(tex, uvAt(p + off)).g, texture(tex, uvAt(p + off * (2.0 - uSpread))).b);
}

// Hyprland's blur tone steps, for the unblurred copy to read as the blur does where they meet: blurprepare.glsl's
// contrast (gain.glsl) and brightness above 1, blur1.glsl's vibrancy once per down pass, blurFinish.glsl's brightness
// below 1. Noise is left out. The prepared buffer holds 0..1 (the monitor's format), so the prepare ends clamped.
vec3 gain(vec3 src, float k) {
    vec3 x = clamp(src, 0.0, 1.0);
    vec3 t = step(0.5, x);
    vec3 y = mix(x, 1.0 - x, t);
    vec3 a = 0.5 * pow(2.0 * y, vec3(k));
    return mix(a, 1.0 - a, t);
}

float sq(float x) {
    return x * x;
}

float doubleCircleSigmoid(float x, float a) {
    a = clamp(a, 0.0, 1.0);
    if (x <= a)
        return a - sqrt(max(a * a - x * x, 0.0));
    return a + sqrt(max(sq(1.0 - a) - sq(x - 1.0), 0.0));
}

vec3 rgb2hsl(vec3 col) {
    float minc  = min(col.r, min(col.g, col.b));
    float maxc  = max(col.r, max(col.g, col.b));
    float delta = maxc - minc;
    float lum   = (minc + maxc) * 0.5;
    float sat   = 0.0;
    float hue   = 0.0;
    if (lum > 0.0 && lum < 1.0)
        sat = delta / ((lum < 0.5 ? lum : 1.0 - lum) * 2.0);
    if (delta > 0.0) {
        vec3 masks = vec3(equal(vec3(maxc), col)) * vec3(notEqual(vec3(maxc), col.gbr));
        vec3 adds  = vec3(0.0, 2.0, 4.0) + vec3(col.g - col.b, col.b - col.r, col.r - col.g) / delta;
        hue        = dot(adds, masks) / 6.0;
        if (hue < 0.0)
            hue += 1.0;
    }
    return vec3(hue, sat, lum);
}

vec3 hsl2rgb(vec3 col) {
    const float THIRD = 1.0 / 3.0;
    float hue = col.x, sat = col.y, lum = col.z;
    vec3  xt;
    if (hue < THIRD)
        xt = vec3(6.0 * (THIRD - hue), 6.0 * hue, 0.0);
    else if (hue < 2.0 * THIRD)
        xt = vec3(0.0, 6.0 * (2.0 * THIRD - hue), 6.0 * (hue - THIRD));
    else
        xt = vec3(6.0 * (hue - 2.0 * THIRD), 0.0, 6.0 * (1.0 - hue));
    xt      = min(xt, 1.0);
    vec3 ct = 2.0 * sat * xt + (1.0 - sat);
    return lum >= 0.5 ? (1.0 - lum) * ct + (2.0 * lum - 1.0) : lum * ct;
}

vec3 vibrancyPass(vec3 color) {
    float darkness  = 1.0 - uVibrancyDarkness;
    vec3  hsl       = rgb2hsl(color);
    float perceived = doubleCircleSigmoid(sqrt(dot(color * color, vec3(0.299, 0.587, 0.114))), 0.8 * darkness);
    float b1        = 0.11 * darkness;
    float boost     = hsl.y > 0.0 ? smoothstep(b1 - 0.33, b1 + 0.33, 1.0 - (sq(1.0 - hsl.y * cos(0.93)) + sq(1.0 - perceived * sin(0.93)))) : 0.0;
    return hsl2rgb(vec3(hsl.x, clamp(hsl.y + boost * uVibrancy / float(uPasses), 0.0, 1.0), hsl.z));
}

vec3 blurTone(vec3 c) {
    if (uContrast != 1.0)
        c = gain(c, uContrast);
    c = clamp(c * max(1.0, uBrightness), 0.0, 1.0);
    if (uVibrancy != 0.0)
        for (int i = 0; i < uPasses; ++i)
            c = vibrancyPass(c);
    return c * min(1.0, uBrightness);
}

#define IOR 1.5
#define BASE 0.3

// The band is a convex bevel, a squircle of power 3 rising inward from the rim (s = 1) to the flat top (s = 0), on a base
// BASE thick. A ray straight down refracts into it (Snell) and travels sideways through the glass under that point.
float bevelHeight(float s) {
    return pow(max(1.0 - s * s * s, 0.0), 1.0 / 3.0);
}

float throughGlass(float s) {
    float z   = bevelHeight(s);
    vec2  nrm = normalize(vec2(s * s, z * z + 1e-6));
    vec2  ray = refract(vec2(0.0, -1.0), nrm, 1.0 / IOR);
    return (ray.x / ray.y) * (BASE + z);
}

// The bevel is read at `held`, which stops 2.5 logical px short of the rim and gets there with slope 0, so the outermost
// px hold the rim's shift instead of jumping to it. 0 at the inner end, 1 at the rim.
float lensShift(float s, float width) {
    float m    = min(2.5 * uScale / max(width, 1e-3), 0.25);
    float held = s - m * pow(s, 1.0 / m);
    return throughGlass(held) / throughGlass(1.0 - m);
}

void main() {
    vec2  p     = v_texcoord * uSize;
    float d     = edgeDistance(p, uRadius);
    float width = min(BAND_PX * uScale, min(uSize.x, uSize.y) * 0.24);
    float t     = clamp(1.0 + d / width, 0.0, 1.0);
    bool  bend  = uBend > 0.0 && t > 0.0;
    bool  rim   = uRim > 0.0 && -d < 7.0 * uScale;
    vec2  n     = bend || rim ? outward(p, width) : vec2(0.0);

    vec3 g;
    if (bend) {
        vec2  off   = n * uBend * uEdge * (width / BAND_PX) * lensShift(t, width);
        float sharp = uHasSharp * smoothstep(SHARP_FROM, 1.0, t);
        g = split(uTex, p, off);
        if (sharp > 0.0)
            g = mix(g, blurTone(split(uSharp, p, off)), sharp);
    } else
        g = texture(uTex, uvAt(p)).rgb;

    float luma = dot(g, vec3(0.2126, 0.7152, 0.0722));
    g = clamp(mix(vec3(luma), g, uSat), 0.0, 1.0);
    g = uLo + (uHi - uLo) * g;

    if (uRim > 0.0) {
        float lift = 0.035 * t * t;
        if (rim) {
            float edge  = 1.0 - smoothstep(0.0, 1.0 * uScale, -d);
            float halo  = 1.0 - smoothstep(0.0, 7.0 * uScale, -d);
            vec2  light = normalize(vec2(-1.0, -1.3));
            float lit   = pow(max(dot(n, light), 0.0), 3.0);
            float back  = pow(max(dot(n, -light), 0.0), 4.0);
            lift += edge * (0.12 + 1.05 * lit + 0.16 * back) + halo * 0.10 * lit;
        }
        g += uRim * uEdge * (0.45 + 0.55 * uFocus) * lift;
    }

    vec4 color = vec4(clamp(g * uTint, 0.0, 1.0), 1.0);
    if (uRadius > 0.0)
        color = rounding(color);
    fragColor = color * uAlpha;
#if MIRROR
    mirrorColor = fragColor;
#endif
})#";

    struct SLocations {
        GLint tex = -1, sharp = -1, hasSharp = -1, uv0 = -1, uv1 = -1, size = -1, topLeft = -1, radius = -1, power = -1, open = -1, scale = -1, alpha = -1;
        GLint bend = -1, spread = -1, lo = -1, hi = -1, sat = -1, rim = -1, edge = -1, focus = -1, tint = -1;
        GLint contrast = -1, brightness = -1, vibrancy = -1, vibrancyDarkness = -1, passes = -1;
    };
    struct SProgram {
        SP<CShader> shader;
        SLocations  loc;
    };
    // [0] writes the framebuffer, [1] also its mirror texture
    std::array<SProgram, 2> g_programs;

    // Where the framebuffer has a mirror texture (an output that is mirrored or recorded while it
    // needs an unmodified copy), Hyprland's shaders are built with USE_MIRROR and write location 1
    // too: without colour management, the same colour as location 0.
    std::string source(bool mirror) {
        return std::format("#version 300 es\n#define MIRROR {}\n#define BAND_PX {:.6f}\n#define SHARP_FROM {:.6f}\n", mirror ? 1 : 0, BAND_PX, SHARP_FROM) + FRAG;
    }

    std::optional<SProgram> build(bool mirror) {
        auto s = makeShared<CShader>();
        if (!s->createProgram(VERT, source(mirror), true))
            return std::nullopt;
        const auto P = s->program();
        SLocations loc;
        loc.tex      = glGetUniformLocation(P, "uTex");
        loc.sharp    = glGetUniformLocation(P, "uSharp");
        loc.hasSharp = glGetUniformLocation(P, "uHasSharp");
        loc.uv0      = glGetUniformLocation(P, "uUV0");
        loc.uv1      = glGetUniformLocation(P, "uUV1");
        loc.size     = glGetUniformLocation(P, "uSize");
        loc.topLeft  = glGetUniformLocation(P, "uTopLeft");
        loc.radius   = glGetUniformLocation(P, "uRadius");
        loc.power    = glGetUniformLocation(P, "uPower");
        loc.open     = glGetUniformLocation(P, "uOpen");
        loc.scale    = glGetUniformLocation(P, "uScale");
        loc.alpha    = glGetUniformLocation(P, "uAlpha");
        loc.bend     = glGetUniformLocation(P, "uBend");
        loc.spread   = glGetUniformLocation(P, "uSpread");
        loc.lo       = glGetUniformLocation(P, "uLo");
        loc.hi       = glGetUniformLocation(P, "uHi");
        loc.sat      = glGetUniformLocation(P, "uSat");
        loc.rim      = glGetUniformLocation(P, "uRim");
        loc.edge     = glGetUniformLocation(P, "uEdge");
        loc.focus    = glGetUniformLocation(P, "uFocus");
        loc.tint     = glGetUniformLocation(P, "uTint");
        loc.contrast         = glGetUniformLocation(P, "uContrast");
        loc.brightness       = glGetUniformLocation(P, "uBrightness");
        loc.vibrancy         = glGetUniformLocation(P, "uVibrancy");
        loc.vibrancyDarkness = glGetUniformLocation(P, "uVibrancyDarkness");
        loc.passes           = glGetUniformLocation(P, "uPasses");
        return SProgram{.shader = s, .loc = loc};
    }

    } // namespace

    bool compileShader() {
        if (shaderReady())
            return true;
        auto plain  = build(false);
        auto mirror = build(true);
        if (!plain || !mirror) {
            if (plain)
                plain->shader->destroy();
            if (mirror)
                mirror->shader->destroy();
            return false;
        }
        g_programs = {std::move(*plain), std::move(*mirror)};
        return true;
    }

    bool shaderReady() {
        return g_programs[0].shader && g_programs[1].shader;
    }

    void destroyShader() {
        for (auto& program : g_programs) {
            if (program.shader)
                program.shader->destroy();
            program = {};
        }
    }

    namespace {

        // what Hyprland multiplies a window's blur by: not responding, or dimmed
        float tintOf(Render::CRenderContext& ctx, const STextureData& data) {
            const auto W = ctx.m_data.currentWindow.lock();
            if (!data.allowDim || !W)
                return 1.F;
            if (W->presentation().notRespondingTint() > 0)
                return 1.F - W->presentation().notRespondingTint();
            if (W->presentation().dimPercent() > 0)
                return 1.F - W->presentation().dimPercent();
            return 1.F;
        }

        GLint wrapMode(uint8_t mode) {
            return mode == WRAP_REPEAT ? GL_REPEAT : GL_CLAMP_TO_EDGE;
        }

        float focusOf(Render::CRenderContext& ctx) {
            const auto W = ctx.m_data.currentWindow.lock();
            return !W || W == Desktop::focusState()->window() ? 1.F : 0.F;
        }

    } // namespace

    SLensShape wholeShape(const CBox& box, const STextureData& data) {
        const bool CUSTOM_UV = data.allowCustomUV && data.primarySurfaceUVTopLeft != Vector2D(-1, -1);
        return {
            .box    = box,
            .uv0    = CUSTOM_UV ? data.primarySurfaceUVTopLeft : Vector2D{0, 0},
            .uv1    = CUSTOM_UV ? data.primarySurfaceUVBottomRight : Vector2D{1, 1},
            .radius = sc<float>(data.round),
            .power  = data.roundingPower,
            .clip   = nullptr,
            .open   = {},
        };
    }

    SLensShape cardShape(const SLensShape& whole, const SCardDraw& card) {
        const auto SIZE = Vector2D{std::max(whole.box.w, 1.0), std::max(whole.box.h, 1.0)};
        const auto SPAN = whole.uv1 - whole.uv0;
        const auto AT   = [&](const Vector2D& px) { return whole.uv0 + (px - whole.box.pos()) / SIZE * SPAN; };
        return {
            .box    = card.box,
            .uv0    = AT(card.box.pos()),
            .uv1    = AT(card.box.pos() + card.box.size()),
            .radius = card.radius,
            .power  = card.power,
            .clip   = &card.clip,
            .open   = card.open,
        };
    }

    void drawLens(Render::GL::CHyprOpenGLImpl* gl, Render::CRenderContext& ctx, const SP<Render::ITexture>& tex, const SP<Render::ITexture>& sharp,
                  std::span<const SLensShape> shapes, const STextureData& data, const SLook& l, bool mirror) {
        if (data.damage->empty())
            return;
        const auto& PROGRAM = g_programs[mirror ? 1 : 0];
        const auto& LOC     = PROGRAM.loc;

        if (sharp) {
            gl->setActiveTexture(GL_TEXTURE1);
            sharp->bind();
            sharp->setTexParameter(GL_TEXTURE_WRAP_S, wrapMode(data.wrapX));
            sharp->setTexParameter(GL_TEXTURE_WRAP_T, wrapMode(data.wrapY));
            sharp->setTexParameter(GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            sharp->setTexParameter(GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        }
        gl->setActiveTexture(GL_TEXTURE0);
        tex->bind();
        tex->setTexParameter(GL_TEXTURE_WRAP_S, wrapMode(data.wrapX));
        tex->setTexParameter(GL_TEXTURE_WRAP_T, wrapMode(data.wrapY));
        tex->setTexParameter(GL_TEXTURE_MAG_FILTER, ctx.m_data.useNearestNeighbor ? GL_NEAREST : tex->magFilter);
        tex->setTexParameter(GL_TEXTURE_MIN_FILTER, ctx.m_data.useNearestNeighbor ? GL_NEAREST : tex->minFilter);

        const auto TINT  = tintOf(ctx, data);
        const auto SCALE = ctx.m_data.pMonitor ? ctx.m_data.pMonitor->m_scale : 1.F;

        auto       shader = gl->useShader(PROGRAM.shader);
        glUniform1i(LOC.tex, 0);
        glUniform1i(LOC.sharp, 1);
        glUniform1f(LOC.hasSharp, sharp ? 1.F : 0.F);
        glUniform1f(LOC.scale, SCALE);
        glUniform1f(LOC.alpha, std::clamp(data.a, 0.F, 1.F));
        glUniform1f(LOC.bend, l.bend);
        glUniform1f(LOC.spread, CHROMA_SPREAD);
        glUniform1f(LOC.lo, l.lo);
        glUniform1f(LOC.hi, l.hi);
        glUniform1f(LOC.sat, l.sat);
        glUniform1f(LOC.rim, l.rim ? 1.F : 0.F);
        glUniform1f(LOC.edge, l.edge);
        glUniform1f(LOC.focus, focusOf(ctx));
        glUniform1f(LOC.tint, TINT);
        if (sharp) {
            static auto PCONTRAST   = CConfigValue<Config::FLOAT>("decoration:blur:contrast");
            static auto PBRIGHTNESS = CConfigValue<Config::FLOAT>("decoration:blur:brightness");
            static auto PVIBRANCY   = CConfigValue<Config::FLOAT>("decoration:blur:vibrancy");
            static auto PDARKNESS   = CConfigValue<Config::FLOAT>("decoration:blur:vibrancy_darkness");
            static auto PPASSES     = CConfigValue<Config::INTEGER>("decoration:blur:passes");
            glUniform1f(LOC.contrast, *PCONTRAST);
            glUniform1f(LOC.brightness, *PBRIGHTNESS);
            glUniform1f(LOC.vibrancy, *PVIBRANCY);
            glUniform1f(LOC.vibrancyDarkness, *PDARKNESS);
            glUniform1i(LOC.passes, sc<GLint>(std::clamp<Config::INTEGER>(*PPASSES, 1, 8)));
        }

        glBindVertexArray(shader->getUniformLocation(SHADER_SHADER_VAO));

        const auto DRAW = [gl, &ctx](const auto& RECT) {
            gl->scissor(ctx, &RECT, ctx.m_data.transformDamage);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        };

        for (const auto& shape : shapes) {
            CBox newBox = shape.box;
            ctx.m_data.renderModif.applyToBox(newBox);
            if (newBox.w < 1 || newBox.h < 1)
                continue;

            const auto MATRIX = g_pHyprRenderer->projectBoxToTarget(ctx, newBox, ::Math::invertTransform(tex->m_transform));
            shader->setUniformMatrix3fv(SHADER_PROJ, 1, GL_TRUE, MATRIX.getMatrix());
            glUniform2f(LOC.uv0, shape.uv0.x, shape.uv0.y);
            glUniform2f(LOC.uv1, shape.uv1.x, shape.uv1.y);
            glUniform2f(LOC.size, newBox.w, newBox.h);
            glUniform2f(LOC.topLeft, newBox.x, newBox.y);
            glUniform1f(LOC.radius, std::max(shape.radius, 0.F));
            glUniform1f(LOC.power, std::max(shape.power, 1.F));
            glUniform4f(LOC.open, shape.open.left, shape.open.top, shape.open.right, shape.open.bottom);

            std::optional<CRegion> clip;
            const auto             NARROW = [&clip](const CRegion& by) {
                if (clip)
                    clip->intersect(by);
                else
                    clip = by.copy();
            };
            if (!ctx.m_data.clipBox.empty())
                NARROW(CRegion{ctx.m_data.clipBox});
            if (!data.clipRegion.empty())
                NARROW(data.clipRegion);
            if (shape.clip)
                NARROW(*shape.clip);
            if (clip) {
                clip->intersect(*data.damage);
                clip->forEachRect(DRAW);
            } else
                data.damage->forEachRect(DRAW);
        }

        glBindVertexArray(0);
        gl->disableScissor();
        tex->unbind();
        if (sharp) {
            gl->setActiveTexture(GL_TEXTURE1);
            sharp->unbind();
            gl->setActiveTexture(GL_TEXTURE0);
        }
    }

} // namespace mars_glass
