// mars-press: clicking a window presses it in a little.
//
// On a left/right click we remember the window and where on it the click
// landed. For the next ~0.3s, right after Hyprland draws that window into the
// frame, a custom pass element copies the frame and redraws just the circle
// under the click through a small shader that bends the content inward, then
// eases it back out. Only pixels inside that circle (and inside the window)
// are rewritten, so blur, opacity and everything else stay exactly as
// Hyprland drew them.
//
// Cost model:
//   idle     listeners on mouse buttons and touch-down, nothing per frame, no timers
//   pressing a render-stage listener; each finished frame damages the dent's
//            box, which makes Hyprland schedule exactly one more frame (vsync-
//            paced, no timer); per frame two scissored draws over the dent box
//
// (v1 used Hyprland's window transformers instead. That path re-blurs the
// whole screen while active, which visibly darkened everything by ~4%.)

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/event/EventBus.hpp>
// Hyprland 0.57 moved Window.hpp into view/window/ and dropped desktop/Workspace.hpp.
#if __has_include(<hyprland/src/desktop/view/window/Window.hpp>)
#include <hyprland/src/desktop/view/window/Window.hpp>
#else
#include <hyprland/src/desktop/view/Window.hpp>
#endif
#include <hyprland/src/desktop/state/ViewState.hpp>
#include <hyprland/src/desktop/state/ViewHitTester.hpp>
#if __has_include(<hyprland/src/desktop/Workspace.hpp>)
#include <hyprland/src/desktop/Workspace.hpp>
#endif
#include <hyprland/src/managers/input/InputManager.hpp>
#include <hyprland/src/managers/eventLoop/EventLoopManager.hpp>
#include <hyprland/src/managers/fullscreen/FullscreenController.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/OpenGL.hpp>
#include <hyprland/src/render/Shader.hpp>
#include <hyprland/src/render/pass/PassElement.hpp>
#include <hyprland/src/config/values/types/BoolValue.hpp>
#include <hyprland/src/config/values/types/FloatValue.hpp>
#include <hyprland/src/output/Monitor.hpp>

// Hyprland 0.57 passes the render state around as a CRenderContext instead of
// keeping it in the renderer (m_renderData/m_renderPass), and moved window
// offsets into presentation(). Both versions build from this file: the
// differences are kept to the small helpers below.
#if __has_include(<hyprland/src/render/Context.hpp>)
#define MARS_HL057 1
#include <hyprland/src/render/Context.hpp>
#include <hyprland/src/render/WindowRenderPresentation.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/input/Keys.hpp>
#include <hyprland/src/state/MonitorState.hpp>
#include <hyprland/src/desktop/state/FocusState.hpp>
#endif

#include <linux/input-event-codes.h>
#include <chrono>
#include <cmath>
#include <vector>

using namespace Render;
using Render::GL::g_pHyprOpenGL;

namespace {

    using Clock = std::chrono::steady_clock;

    // ------------------------------------------------------------ 0.56 / 0.57
#ifdef MARS_HL057
    using RenderCtx = Render::CRenderContext;
    auto& renderData(RenderCtx& ctx) {
        return ctx.m_data;
    }
    void scissorTo(RenderCtx& ctx, const CBox& box) {
        g_pHyprOpenGL->scissor(ctx, box);
    }
    void scissorOff(RenderCtx& ctx) {
        g_pHyprOpenGL->scissor(ctx, (const pixman_box32*)nullptr);
    }
    Mat3x3 projectToTarget(RenderCtx& ctx, const CBox& box) {
        return g_pHyprRenderer->projectBoxToTarget(ctx, box);
    }
    auto bindTempFB(RenderCtx& ctx, SP<IFramebuffer> fb) {
        return g_pHyprRenderer->bindTempFB(ctx, std::move(fb));
    }
    // The renderer's own context is protected; reach it the standard way, via a
    // member pointer named from a subclass (never instantiated).
    struct SRendererAccess : Render::IHyprRenderer {
        static RenderCtx& context() {
            return (*g_pHyprRenderer).*(&SRendererAccess::m_context);
        }
    };
    CRenderPass& renderPass() {
        return SRendererAccess::context().m_pass;
    }
    bool superHeld() {
        return static_cast<bool>(g_pInputManager->getModsFromAllKBs() & Input::ModifierMask{Input::HL_MODIFIER_META});
    }
#else
    struct RenderCtx {}; // 0.56: render state is global to the renderer
    auto& renderData(RenderCtx&) {
        return g_pHyprRenderer->m_renderData;
    }
    void scissorTo(RenderCtx&, const CBox& box) {
        g_pHyprOpenGL->scissor(box);
    }
    void scissorOff(RenderCtx&) {
        g_pHyprOpenGL->scissor(nullptr);
    }
    Mat3x3 projectToTarget(RenderCtx&, const CBox& box) {
        return g_pHyprRenderer->projectBoxToTarget(box);
    }
    auto bindTempFB(RenderCtx&, SP<IFramebuffer> fb) {
        return g_pHyprRenderer->bindTempFB(std::move(fb));
    }
    CRenderPass& renderPass() {
        return g_pHyprRenderer->m_renderPass;
    }
    bool superHeld() {
        return g_pInputManager->getModsFromAllKBs() & HL_MODIFIER_META;
    }
#endif

    HANDLE PHANDLE = nullptr;

    struct {
        SP<Config::Values::CBoolValue>  enabled;
        SP<Config::Values::CBoolValue>  rightClick;
        SP<Config::Values::CBoolValue>  touch;
        SP<Config::Values::CBoolValue>  skipFullscreen;
        SP<Config::Values::CFloatValue> dent;
        SP<Config::Values::CFloatValue> radius;
        SP<Config::Values::CFloatValue> shade;
        SP<Config::Values::CFloatValue> speed;
        SP<Config::Values::CFloatValue> debugHold; // non-zero: freeze the effect at this strength
    } cfg;

    // ------------------------------------------------------------ animation

    constexpr double ATTACK  = 0.07;
    constexpr double RELEASE = 0.22;
    constexpr double LENGTH  = ATTACK + RELEASE;

    // in quickly, back out smoothly, no overshoot (overshoot reads as a ripple)
    double pressAmount(double t) {
        if (t <= 0 || t >= LENGTH)
            return 0;
        if (t < ATTACK) {
            const double x = t / ATTACK;
            return 1.0 - (1.0 - x) * (1.0 - x) * (1.0 - x); // ease-out cubic
        }
        const double x = (t - ATTACK) / RELEASE;
        return 1.0 - x * x * (3.0 - 2.0 * x); // smoothstep down
    }

    struct SPress {
        PHLWINDOWREF      window;
        Vector2D          rel; // where on the window the click landed, as a fraction of its size
        Clock::time_point start;
        uint64_t          lastFrame = 0;

        double            elapsed() const {
            return std::chrono::duration<double>(Clock::now() - start).count() * std::max(0.1F, cfg.speed->value());
        }
        double amount() const {
            const double HOLD = cfg.debugHold->value();
            return HOLD != 0 ? HOLD : pressAmount(elapsed());
        }
        bool done() const {
            return cfg.debugHold->value() == 0 && elapsed() >= LENGTH;
        }
    };

    std::vector<SPress>       g_presses;
    uint64_t                  g_frame = 0;
    CHyprSignalListener       g_buttonListener, g_touchListener, g_stageListener;
    UP<SEventLoopDoLaterLock> g_unsubscribe;

    // The window's main box as it's drawn this frame (workspace slide and
    // floating offset included), in global logical coords. Both drawing and
    // damage use this, so they always agree.
    CBox drawnBox(const PHLWINDOW& w) {
#ifdef MARS_HL057
        // already accounts for pinned windows (no workspace offset)
        const auto PRES = w->presentation().renderPresentation();
        Vector2D   pos  = w->positionAnimation()->value() + PRES.floatingOffset + PRES.workspaceOffset;
#else
        Vector2D pos = w->positionAnimation()->value() + w->m_floatingOffset;
        if (w->m_workspace && !w->m_pinned)
            pos += w->m_workspace->m_renderOffset->value();
#endif
        return {pos, w->sizeAnimation()->value()};
    }

    void damageDent(const SPress& p) {
        const auto W = p.window.lock();
        if (!W)
            return;
        const CBox     BOX    = drawnBox(W);
        const Vector2D CENTER = BOX.pos() + p.rel * BOX.size();
        const double   R      = cfg.radius->value() + 2;
        g_pHyprRenderer->damageBox(CBox{CENTER - Vector2D{R, R}, {2 * R, 2 * R}});
    }

    // ------------------------------------------------------------ shader

    const char* VERT = R"#(#version 300 es
uniform mat3 proj;
in vec2 pos;
in vec2 texcoord;
out vec2 v_texcoord;
void main() {
    gl_Position = vec4(proj * vec3(pos, 1.0), 1.0);
    v_texcoord = texcoord;
})#";

    // Drawn as a full-frame quad but scissored to the dent's box, so only those
    // pixels run. With uAmount = 0 it's an exact copy, which is how we snapshot.
    const char* FRAG = R"#(#version 300 es
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
uniform vec2  uFbSize;   // px
uniform vec2  uCenter;   // click point, px
uniform vec4  uClip;     // window box, px: x0 y0 x1 y1 (never sample outside it)
uniform float uAmount;   // animation, 0 .. 1
uniform float uDent;     // how far content is pulled in at the click point
uniform float uRadius;   // dent radius, px
uniform float uShade;    // darkening at the bottom of the dent
layout(location = 0) out vec4 fragColor;

ivec2 lo, hi; // window box in texels, for clamping reads

vec4 at(ivec2 i) {
    return texelFetch(tex, clamp(i, lo, hi), 0);
}

// Catmull-Rom (bicubic) sample at q, in px with texel centers at +0.5.
// Bilinear would blend the 4 nearest texels and visibly soften text; this
// keeps edges crisp. The result is clamped to the 4 nearest texels so sharp
// edges don't get light/dark halos.
vec4 sampleSharp(vec2 q) {
    vec2  t = q - 0.5;
    ivec2 b = ivec2(floor(t));
    vec2  f = t - floor(t);

    vec2  w[4];
    w[0] = f * (-0.5 + f * (1.0 - 0.5 * f));
    w[1] = 1.0 + f * f * (-2.5 + 1.5 * f);
    w[2] = f * (0.5 + f * (2.0 - 1.5 * f));
    w[3] = f * f * (-0.5 + 0.5 * f);

    vec4 sum = vec4(0.0);
    for (int y = 0; y < 4; y++) {
        vec4 row = vec4(0.0);
        for (int x = 0; x < 4; x++)
            row += w[x].x * at(b + ivec2(x - 1, y - 1));
        sum += w[y].y * row;
    }

    vec4 a = at(b), c = at(b + ivec2(1, 0)), d = at(b + ivec2(0, 1)), e = at(b + ivec2(1, 1));
    return clamp(sum, min(min(a, c), min(d, e)), max(max(a, c), max(d, e)));
}

void main() {
    vec2  p = v_texcoord * uFbSize;
    vec2  d = p - uCenter;
    float r = length(d) / uRadius;
    if (r >= 1.0 || uAmount == 0.0) {
        fragColor = texelFetch(tex, ivec2(p), 0);
        return;
    }
    lo = ivec2(ceil(uClip.xy));
    hi = ivec2(floor(uClip.zw)) - 1;

    float k = 1.0 - r * r;
    float f = k * k; // 1 at the click, 0 at the edge, smooth both ends
    vec2  q = uCenter + d * (1.0 + uAmount * uDent * f);
    vec4  c = sampleSharp(q);
    c.rgb *= 1.0 - uShade * uAmount * f;
    fragColor = c;
})#";

    SP<CShader> g_shader;
    struct {
        GLint fbSize = -1, center = -1, clip = -1, amount = -1, dent = -1, radius = -1, shade = -1;
    } g_loc;
    bool g_shaderFailed = false;

    // compiled on the first dent (needs the GL context), kept until unload (a few KB)
    bool ensureShader() {
        if (g_shader)
            return true;
        if (g_shaderFailed)
            return false;

        auto s = makeShared<CShader>();
        if (!s->createProgram(VERT, FRAG, true /* dynamic: return false instead of asserting */)) {
            g_shaderFailed = true;
            HyprlandAPI::addNotification(PHANDLE, "[mars-press] shader failed to compile, see the Hyprland log", CHyprColor{1.0, 0.2, 0.2, 1.0}, 5000);
            return false;
        }

        const auto P = s->program();
        g_loc.fbSize = glGetUniformLocation(P, "uFbSize");
        g_loc.center = glGetUniformLocation(P, "uCenter");
        g_loc.clip   = glGetUniformLocation(P, "uClip");
        g_loc.amount = glGetUniformLocation(P, "uAmount");
        g_loc.dent   = glGetUniformLocation(P, "uDent");
        g_loc.radius = glGetUniformLocation(P, "uRadius");
        g_loc.shade  = glGetUniformLocation(P, "uShade");
        g_shader     = s;
        return true;
    }

    // ------------------------------------------------------------ the dent

    constexpr const char* DENT_PASS_NAME = "CMarsPressDent";

    class CDentElement : public IPassElement {
      public:
        CDentElement(const Vector2D& center, const CBox& window, double amount) : m_center(center), m_window(window), m_amount(amount) {}

#ifdef MARS_HL057
        std::vector<UP<IPassElement>> draw(RenderCtx& ctx) override {
            drawDent(ctx);
            return {};
        }
        bool needsLiveBlur(RenderCtx&) override {
            return false;
        }
        bool needsPrecomputeBlur(RenderCtx&) override {
            return false;
        }
#else
        std::vector<UP<IPassElement>> draw() override {
            RenderCtx ctx;
            drawDent(ctx);
            return {};
        }
        bool needsLiveBlur() override {
            return false;
        }
        bool needsPrecomputeBlur() override {
            return false;
        }
#endif
        const char* passName() override {
            return DENT_PASS_NAME;
        }
        ePassElementType type() override {
            return EK_CUSTOM;
        }

      private:
        Vector2D m_center; // px in the frame
        CBox     m_window; // px in the frame
        double   m_amount;

        void     drawPass(RenderCtx& ctx, const SP<ITexture>& tex, const Vector2D& fb, const CBox& scissor, double amount, double radius) {
            const bool BLEND = glIsEnabled(GL_BLEND);
            g_pHyprOpenGL->blend(false); // replace pixels, don't composite over them
            scissorTo(ctx, scissor);

            auto shader = g_pHyprOpenGL->useShader(g_shader);
            shader->setUniformMatrix3fv(SHADER_PROJ, 1, GL_TRUE, projectToTarget(ctx, CBox{0, 0, fb.x, fb.y}).getMatrix());
            shader->setUniformInt(SHADER_TEX, 0);
            glUniform2f(g_loc.fbSize, fb.x, fb.y);
            glUniform2f(g_loc.center, m_center.x, m_center.y);
            glUniform4f(g_loc.clip, m_window.x, m_window.y, m_window.x + m_window.w, m_window.y + m_window.h);
            glUniform1f(g_loc.amount, amount);
            glUniform1f(g_loc.dent, cfg.dent->value());
            glUniform1f(g_loc.radius, radius);
            glUniform1f(g_loc.shade, cfg.shade->value());

            glActiveTexture(GL_TEXTURE0);
            tex->bind();
            glBindVertexArray(shader->getUniformLocation(SHADER_SHADER_VAO));
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
            glBindVertexArray(0);
            tex->unbind();

            scissorOff(ctx);
            g_pHyprOpenGL->blend(BLEND);
        }

        void drawDent(RenderCtx& ctx) {
            auto& rd  = renderData(ctx);
            auto  mon = rd.pMonitor.lock();
            auto  cur = rd.currentFB;
            if (!mon || !cur || !cur->getTexture() || !ensureShader())
                return;

            const double R    = std::max(1.0, (double)cfg.radius->value() * mon->m_scale);
            const CBox   DENT = CBox{m_center - Vector2D{R, R}, {2 * R, 2 * R}}.intersection(m_window).round();
            if (DENT.empty())
                return;

            // Hyprland's shared per-monitor scratch buffer: pooled and reused by
            // its own effects (blur etc.), freed by Hyprland when unused for a while.
            auto snap = mon->resources()->getUnusedWorkBuffer();
            if (!snap)
                return;

            const Vector2D FB = cur->m_size;

            // 1. snapshot the dent's box of the frame (can't read the frame while drawing into it)
            {
                auto guard = bindTempFB(ctx, snap);
                drawPass(ctx, cur->getTexture(), FB, DENT, 0.0, R);
            }
            // 2. draw it back, bent
            drawPass(ctx, snap->getTexture(), FB, DENT, m_amount, R);
        }
    };

    // ------------------------------------------------------------ driving

    void queueDent([[maybe_unused]] RenderCtx& ctx, const PHLWINDOW& w, const PHLMONITOR& m) {
        // The math assumes an unrotated output; on a rotated/flipped one the
        // dent would land in the wrong place, so leave those alone.
        if (m->m_transform != WL_OUTPUT_TRANSFORM_NORMAL)
            return;

        for (auto& p : g_presses) {
            if (p.window.lock() != w)
                continue;
            // a window can be drawn in two passes (main, then popups); dent the
            // first only, so a menu that just opened at the cursor isn't bent
            if (p.lastFrame == g_frame)
                return;
            p.lastFrame = g_frame;

            const double A = p.amount();
            if (A < 0.001)
                return;

            const CBox     BOX    = drawnBox(w);
            const CBox     WIN    = BOX.copy().translate(-m->m_position).scale(m->m_scale);
            const Vector2D CENTER = (BOX.pos() + p.rel * BOX.size() - m->m_position) * m->m_scale;

#ifdef MARS_HL057
            Render::IHyprRenderer::addPassElement(ctx, makeUnique<CDentElement>(CENTER, WIN, A));
#else
            g_pHyprRenderer->addPassElement(makeUnique<CDentElement>(CENTER, WIN, A));
#endif
            return;
        }
    }

    // after each finished frame: ask for one more while any press is running
    void afterFrame() {
        std::erase_if(g_presses, [](const SPress& p) {
            if (!p.window.lock())
                return true;
            damageDent(p); // schedules the next frame; on the last one it repaints flat
            return p.done();
        });

        // Nothing left: stop listening to render stages. Not from inside this
        // signal's own emit, though; the lock cancels it if we're unloaded first.
        if (g_presses.empty())
            g_unsubscribe = g_pEventLoopManager->doLaterLock([] {
                if (g_presses.empty())
                    g_stageListener.reset();
            });
    }

    void onRenderStage(eRenderStage stage, RenderCtx* ctx) {
        switch (stage) {
            case RENDER_BEGIN: g_frame++; break;
            case RENDER_POST: afterFrame(); break;
            case RENDER_POST_WINDOW: {
                if (!ctx)
                    break;
                auto& rd = renderData(*ctx);
                auto  w  = rd.currentWindow.lock();
                auto  m  = rd.pMonitor.lock();
                if (w && m && !g_presses.empty())
                    queueDent(*ctx, w, m);
                break;
            }
            default: break;
        }
    }

    void startPress(const PHLWINDOW& w, const Vector2D& mouse) {
        const CBox BOX = drawnBox(w);
        if (BOX.w < 1 || BOX.h < 1)
            return;

        // presses that never got a frame (e.g. screen off) don't pile up
        std::erase_if(g_presses, [](const SPress& p) { return !p.window.lock() || p.done(); });

        const Vector2D REL = ((mouse - BOX.pos()) / BOX.size()).clamp({0, 0}, {1, 1});

        auto it = std::ranges::find_if(g_presses, [&](const SPress& p) { return p.window.lock() == w; });
        if (it == g_presses.end())
            g_presses.push_back(SPress{.window = w, .rel = REL, .start = Clock::now(), .lastFrame = 0});
        else {
            damageDent(*it); // the old spot, in case the new click is elsewhere
            it->rel   = REL;
            it->start = Clock::now();
        }

        if (!g_stageListener)
#ifdef MARS_HL057
            g_stageListener = Event::bus()->m_events.render.stage.listen([](const Event::SRenderStageEvent& e) {
                onRenderStage(e.stage, e.context ? &e.context->get() : nullptr);
            });
#else
            g_stageListener = Event::bus()->m_events.render.stage.listen([](eRenderStage stage) {
                RenderCtx ctx;
                onRenderStage(stage, &ctx);
            });
#endif

        for (auto const& p : g_presses)
            damageDent(p); // kicks off the first frame
    }

    PHLWINDOW windowAt(const Vector2D& pos) {
        return Desktop::viewState()->hitTest().windowAt(pos, Desktop::View::RESERVED_EXTENTS | Desktop::View::INPUT_EXTENTS | Desktop::View::ALLOW_FLOATING);
    }

    PHLWINDOW windowUnderCursor(Vector2D& mouse) {
        mouse = g_pInputManager->getMouseCoordsInternal();
        return windowAt(mouse);
    }

    // a press at `pos` (global logical coords), from a click or a touch
    void pressAt(const Vector2D& pos) {
        const auto W = windowAt(pos);
#ifdef MARS_HL057
        if (!W || !W->mapped() || W->isHidden())
#else
        if (!W || !W->m_isMapped || W->isHidden())
#endif
            return;
        if (cfg.skipFullscreen->value() && Fullscreen::controller()->isFullscreen(W))
            return;

        startPress(W, pos);
    }

    void onButton(const IPointer::SButtonEvent& e) {
        if (e.state != WL_POINTER_BUTTON_STATE_PRESSED || !cfg.enabled->value())
            return;
        if (e.button != BTN_LEFT && !(e.button == BTN_RIGHT && cfg.rightClick->value()))
            return;
        // SUPER+drag moves/resizes windows; don't dent those
        if (superHeld())
            return;

        pressAt(g_pInputManager->getMouseCoordsInternal());
    }

#ifdef MARS_HL057
    // A finger doesn't move the cursor, so the window under the cursor is the
    // wrong one. The event's position is 0..1 across the touchscreen's monitor:
    // the output the device is bound to, else the focused one (as Hyprland does).
    void onTouchDown(const ITouch::SDownEvent& e) {
        if (!cfg.enabled->value() || !cfg.touch->value())
            return;

        PHLMONITOR mon;
        if (e.device && !e.device->m_boundOutput.empty())
            for (auto const& m : State::monitorState()->monitors())
                if (m->m_name == e.device->m_boundOutput)
                    mon = m;
        if (!mon)
            mon = Desktop::focusState()->monitor();
        if (!mon)
            return;

        pressAt(mon->m_position + e.pos * mon->m_size);
    }
#endif

} // namespace

// ---------------------------------------------------------------- plugin

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()}) {
        HyprlandAPI::addNotification(PHANDLE, "[mars-press] built for a different Hyprland, run: make -C ~/stow/projects/mars-press install",
                                     CHyprColor{1.0, 0.2, 0.2, 1.0}, 8000);
        throw std::runtime_error("[mars-press] version mismatch");
    }

    using namespace Config::Values;
    cfg.enabled        = makeShared<CBoolValue>("plugin:mars_press:enabled", "dent windows on click", true);
    cfg.rightClick     = makeShared<CBoolValue>("plugin:mars_press:right_click", "also on right click", true);
    cfg.touch          = makeShared<CBoolValue>("plugin:mars_press:touch", "also on touchscreen taps", true);
    cfg.skipFullscreen = makeShared<CBoolValue>("plugin:mars_press:skip_fullscreen", "leave fullscreen windows alone", true);
    cfg.dent           = makeShared<CFloatValue>("plugin:mars_press:dent", "how deep the dent is", 0.06F, SFloatValueOptions{.min = 0.F, .max = 0.5F});
    cfg.radius         = makeShared<CFloatValue>("plugin:mars_press:radius", "dent radius in px", 160.F, SFloatValueOptions{.min = 10.F, .max = 2000.F});
    cfg.shade          = makeShared<CFloatValue>("plugin:mars_press:shade", "darkening in the dent", 0.F, SFloatValueOptions{.min = 0.F, .max = 1.F});
    cfg.speed          = makeShared<CFloatValue>("plugin:mars_press:speed", "animation speed multiplier", 1.F, SFloatValueOptions{.min = 0.1F, .max = 5.F});
    cfg.debugHold      = makeShared<CFloatValue>("plugin:mars_press:debug_hold", "non-zero freezes the effect at this strength", 0.F, SFloatValueOptions{.min = 0.F, .max = 1.F});
    for (const auto& v : std::initializer_list<SP<IValue>>{cfg.enabled, cfg.rightClick, cfg.touch, cfg.skipFullscreen, cfg.dent, cfg.radius, cfg.shade, cfg.speed, cfg.debugHold})
        HyprlandAPI::addConfigValueV2(PHANDLE, v);

    // `hyprctl eval 'hl.plugin.mars_press.poke()'`: press the window under the cursor, as if clicked
    HyprlandAPI::addLuaFunction(PHANDLE, "mars_press", "poke", [](lua_State*) -> int {
        Vector2D   mouse;
        if (const auto W = windowUnderCursor(mouse))
            startPress(W, mouse);
        return 0;
    });

    g_buttonListener = Event::bus()->m_events.input.mouse.button.listen([](const IPointer::SButtonEvent& e, Event::SCallbackInfo&) { onButton(e); });
#ifdef MARS_HL057
    g_touchListener = Event::bus()->m_events.input.touch.down.listen([](const ITouch::SDownEvent& e, Event::SCallbackInfo&) { onTouchDown(e); });
#endif

    return {"mars-press", "windows dent in a little where you click", "marsian", "0.4"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    g_buttonListener.reset();
    g_touchListener.reset();
    g_stageListener.reset();
    g_unsubscribe.reset(); // cancel a pending deferred call into code that's about to be unmapped
    HyprlandAPI::removeLuaFunction(PHANDLE, "mars_press", "poke");

    // The render pass is only cleared when the *next* frame begins, so the last
    // frame's dent elements are still in it. Their code is about to be unmapped;
    // destroying them later would crash Hyprland.
    renderPass().removeAllOfType(DENT_PASS_NAME);

    for (auto const& p : g_presses)
        damageDent(p); // repaint any dent still on screen
    g_presses.clear();

    if (g_shader) {
        g_pHyprOpenGL->makeEGLCurrent();
        g_shader->destroy();
        g_shader.reset();
    }
}
