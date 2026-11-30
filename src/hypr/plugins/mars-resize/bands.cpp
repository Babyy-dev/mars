// mars-resize: the band-moving shader and the pass that draws a frame through it.
#include "bands.hpp"

namespace mars_resize {

    // ------------------------------------------------------------ drawing a frame into its box

    // How a frame `own` px long fills a box `box` px long: (p0, p1, q0, q1), box px p0..p1
    // show frame px q0..q1 stretched, and the rest 1:1 on either side. Only a flat band may
    // change length; otherwise the whole axis scales.
    Map axisMap(double own, double box, const double band[2], bool* moved) {
        *moved = false;
        if (std::abs(own - box) < 0.5)
            return {0.F, 0.F, 0.F, 0.F};
        const double A = band[0], WIDTH = band[1] - band[0];
        if (cfg.bands->value() && WIDTH >= MIN_BAND_PX) {
            const double LEN = WIDTH + (box - own); // the band's length in the box
            if (LEN >= 1 && LEN <= WIDTH * STRETCH) {
                *moved = true;
                return {(float)A, (float)(A + LEN), (float)A, (float)(A + WIDTH)};
            }
        }
        return {0.F, (float)box, 0.F, (float)own};
    }

    const char* VERT = R"#(#version 300 es
uniform mat3 proj;
in vec2 pos;
in vec2 texcoord;
out vec2 v_texcoord;
void main() {
    gl_Position = vec4(proj * vec3(pos, 1.0), 1.0);
    v_texcoord = texcoord;
})#";

    const char* FRAG = R"#(#version 300 es
precision highp float;
in vec2 v_texcoord;
uniform sampler2D uTex;
uniform vec2 uFbSize;         // target, px
uniform vec2 uOut;            // the box, px, at the target's top left
uniform vec2 uSize, uTexSize; // the frame and its texture, px
uniform vec4 uMap[2];         // per axis: box px p0..p1 show frame px q0..q1, 1:1 elsewhere
layout(location = 0) out vec4 fragColor;

float axis(float d, vec4 m) {
    if (d < m.x)
        return d;
    if (d < m.y)
        return m.z + (d - m.x) * (m.w - m.z) / (m.y - m.x);
    return d - m.y + m.w;
}

void main() {
    vec2 p = clamp(v_texcoord * uFbSize, vec2(0.5), uOut - 0.5);
    vec2 q = vec2(axis(p.x, uMap[0]), axis(p.y, uMap[1]));
    fragColor = texture(uTex, clamp(q, vec2(0.5), uSize - 0.5) / uTexSize);
})#";

    struct {
        GLint tex = -1, fbSize = -1, out = -1, size = -1, texSize = -1, map = -1;
    } g_loc;
    bool g_shaderFailed = false;

    bool ensureShader() {
        if (g_shader)
            return true;
        if (g_shaderFailed)
            return false;
        auto s = makeShared<CShader>();
        if (!s->createProgram(VERT, FRAG, true)) {
            g_shaderFailed = true;
            return false;
        }
        const auto P  = s->program();
        g_loc.tex     = glGetUniformLocation(P, "uTex");
        g_loc.fbSize  = glGetUniformLocation(P, "uFbSize");
        g_loc.out     = glGetUniformLocation(P, "uOut");
        g_loc.size    = glGetUniformLocation(P, "uSize");
        g_loc.texSize = glGetUniformLocation(P, "uTexSize");
        g_loc.map     = glGetUniformLocation(P, "uMap");
        g_shader      = s;
        return true;
    }

    // `frame` with its flat bands moved, into `out`, boxPx at its top left. Outside any render pass only.
    bool drawBands(const SFrame& frame, SP<IFramebuffer>& out, const PHLMONITOR& mon, const Vector2D& boxPx, const std::array<Map, 2>& maps) {
        if (g_pHyprRenderer->context().active() || !ensureShader() || !frame.fb || !readyTarget(out, mon, "mars-resize band"))
            return false;
        const auto T = frame.fb->getTexture();
        if (!T)
            return false;

        CRegion damage{0, 0, boxPx.x + 2, boxPx.y + 2};
        if (!g_pHyprRenderer->beginFullFakeRender(mon, damage, out))
            return false;
        auto&          ctx   = g_pHyprRenderer->context();
        const Vector2D FB    = out->m_size;
        const bool     BLEND = glIsEnabled(GL_BLEND);
        g_pHyprOpenGL->blend(false);
        g_pHyprOpenGL->scissor(ctx, CBox{0, 0, boxPx.x, boxPx.y});
        auto shader = g_pHyprOpenGL->useShader(g_shader);
        shader->setUniformMatrix3fv(SHADER_PROJ, 1, GL_TRUE, g_pHyprRenderer->projectBoxToTarget(ctx, CBox{0, 0, FB.x, FB.y}).getMatrix());
        glUniform1i(g_loc.tex, 0);
        glUniform2f(g_loc.fbSize, FB.x, FB.y);
        glUniform2f(g_loc.out, boxPx.x, boxPx.y);
        glUniform2f(g_loc.size, frame.size.x, frame.size.y);
        glUniform2f(g_loc.texSize, T->m_size.x, T->m_size.y);
        const std::array<float, 8> MAPS = {maps[0][0], maps[0][1], maps[0][2], maps[0][3], maps[1][0], maps[1][1], maps[1][2], maps[1][3]};
        glUniform4fv(g_loc.map, 2, MAPS.data());
        g_pHyprOpenGL->setActiveTexture(GL_TEXTURE0);
        T->bind();
        T->setTexParameter(GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        T->setTexParameter(GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glBindVertexArray(shader->getUniformLocation(SHADER_SHADER_VAO));
        glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        glBindVertexArray(0);
        T->unbind();
        g_pHyprOpenGL->scissor(ctx, (const pixman_box32*)nullptr);
        g_pHyprOpenGL->blend(BLEND);
        g_pHyprRenderer->endRender();
        return true;
    }

} // namespace mars_resize
