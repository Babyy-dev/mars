#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/ipc/s2/S2.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/desktop/view/window/WindowMetadata.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/desktop/view/window/WindowGroupMembership.hpp>
#include <hyprland/src/desktop/state/FocusState.hpp>
#include <hyprland/src/layout/LayoutManager.hpp>
#include <hyprland/src/layout/target/Target.hpp>
#include <hyprland/src/layout/target/WindowTarget.hpp>
#include <hyprland/src/layout/space/Space.hpp>
#include <hyprland/src/layout/algorithm/Algorithm.hpp>
#include <hyprland/src/layout/algorithm/TiledAlgorithm.hpp>
#include <hyprland/src/workspace/HLWorkspace.hpp>
#include <hyprland/src/state/workspace/Resolver.hpp>
#include <hyprland/src/state/workspace/State.hpp>
#include <hyprland/src/output/Monitor.hpp>
#include <hyprland/src/config/ConfigValue.hpp>
#include <hyprland/src/config/values/types/ColorValue.hpp>
#include <hyprland/src/config/values/types/FloatValue.hpp>
#include <hyprland/src/config/values/types/StringValue.hpp>
#include <hyprland/src/config/shared/complex/ComplexDataTypes.hpp>
#include <hyprland/src/config/shared/workspace/WorkspaceRuleManager.hpp>
#include <hyprland/src/managers/eventLoop/EventLoopManager.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/Texture.hpp>
#include <hyprland/src/render/scene/SceneSelection.hpp>
#include <hyprland/src/render/pass/RectPassElement.hpp>
#include <hyprland/src/render/pass/BorderPassElement.hpp>
#include <hyprland/src/render/pass/TexPassElement.hpp>
#include <hyprland/src/render/decorations/AnimatedDecorationGradient.hpp>
#include <hyprland/src/render/decorations/CHyprBorderDecoration.hpp>
#include <hyprland/src/animation/AnimationManager.hpp>
#include <hyprland/src/config/shared/animation/AnimationTree.hpp>
#include <hyprland/src/managers/eventLoop/EventLoopTimer.hpp>
#include <hyprland/src/managers/input/InputManager.hpp>
#include <hyprland/src/managers/fullscreen/FullscreenController.hpp>
#include <hyprland/src/config/shared/actions/ConfigActions.hpp>
#include <hyprland/src/desktop/rule/Engine.hpp>
#include <hyprland/src/desktop/rule/windowRule/WindowRule.hpp>
#include <hyprland/src/helpers/math/Expression.hpp>
#include <hyprland/src/helpers/TagKeeper.hpp>
#include <hyprgraphics/image/Image.hpp>
#include <lua.hpp>

#include <algorithm>
#include <cmath>
#include <fstream>
#include <ranges>
#include <regex>
#include <set>
#include <stdexcept>
#include <string>
#include <typeinfo>
#include <unordered_map>
#include <unistd.h>
#include <vector>

namespace {

struct SFeel {
    double response;
    double damping;
};

#include "feels.hpp"

HANDLE PHANDLE = nullptr;

constexpr double ICON_PX      = 72;
constexpr double TILE_RADIUS  = 18;
constexpr double LETTER_PX    = 34;
constexpr double CAPTION_PX   = 19;
constexpr double CAPTION_LINE = 1.4;
constexpr double CAPTION_GAP  = 18;
constexpr double CAPTION_A    = 0.75;
constexpr double TILE_A       = 0.12;
constexpr double FROM_SCALE   = 0.90;
constexpr double SETTLE_MS    = 400;
constexpr double LAYER_WAIT_MS = 2000;
constexpr int    RETRY_MS     = 30;

struct SConfig {
    SP<Config::Values::CColorValue>  bg;
    SP<Config::Values::CColorValue>  fg;
    SP<Config::Values::CFloatValue>  glassAlpha;
    SP<Config::Values::CStringValue> font;
} cfg;

CHyprColor colorOf(const SP<Config::Values::CColorValue>& v, double alpha) {
    CHyprColor c{sc<uint64_t>(v->value())};
    c.a *= alpha;
    return c;
}

double spring(SFeel feel, double ms) {
    if (ms <= 0)
        return 0;
    const double T = ms / 1000, W = 2 * M_PI / feel.response, Z = feel.damping;
    if (Z >= 1)
        return 1 - std::exp(-W * T) * (1 + W * T);
    const double WD = W * std::sqrt(1 - Z * Z);
    return 1 - std::exp(-Z * W * T) * (std::cos(WD * T) + (Z * W / WD) * std::sin(WD * T));
}

double settleMs(SFeel feel) {
    for (double ms = 0; ms < 5000; ms += 4)
        if (std::abs(1 - spring(feel, ms)) < 1e-3 && std::abs(1 - spring(feel, ms + 40)) < 1e-3)
            return ms + 40;
    return 5000;
}

double sinceMs(const Time::steady_tp& from, const Time::steady_tp& now) {
    return std::chrono::duration<double, std::milli>(now - from).count();
}

void post(const std::string& data) {
    if (const auto& s = IPC::Socket2::sock())
        s->postEvent({.event = "hyprskeleton", .data = data});
}

std::string boxText(const CBox& b) {
    return std::format("{},{},{},{}", sc<int>(b.x), sc<int>(b.y), sc<int>(b.w), sc<int>(b.h));
}

int borderSize() {
    static auto PBORDER = CConfigValue<Config::INTEGER>("general:border_size");
    return *PBORDER;
}

CBox windowBoxFor(const CBox& node, const SP<Layout::CSpace>& space) {
    static auto PGAPSIN = CConfigValue<Config::IComplexConfigValue>("general:gaps_in");
    auto        gaps    = *sc<Config::CCssGapData*>(PGAPSIN.ptr());
    if (const auto RULE = Config::workspaceRuleMgr()->getWorkspaceRuleFor(space->workspace()); RULE && RULE->m_gapsIn)
        gaps = *RULE->m_gapsIn;
    const auto& AREA  = space->workArea();
    const bool  LEFT  = STICKS(node.x, AREA.x);
    const bool  RIGHT = STICKS(node.x + node.w, AREA.x + AREA.w);
    const bool  TOP   = STICKS(node.y, AREA.y);
    const bool  BOT   = STICKS(node.y + node.h, AREA.y + AREA.h);
    const auto  TL    = Vector2D(sc<double>(LEFT ? 0 : gaps.m_left), sc<double>(TOP ? 0 : gaps.m_top));
    const auto  BR    = Vector2D(sc<double>(RIGHT ? 0 : gaps.m_right), sc<double>(BOT ? 0 : gaps.m_bottom));
    CBox        b     = {node.pos() + TL, node.size() - TL - BR};
    b.round();
    return b;
}

struct SCard {
    std::string                  token;
    PHLWORKSPACEREF              workspace;
    CBox                         box;
    bool                         mars = false;
    bool                         floating = false;
    bool                         landing = false;
    Time::steady_tp              bornAt;
    std::optional<Time::steady_tp> leaveAt;
    PHLWINDOWREF                 handoff;
    bool                         claimed = false;
    std::string                  letter;
    SP<Hyprgraphics::CCairoSurface> iconPixels;
    double                       iconScale = 0;
    SP<Render::ITexture>         iconTex, letterTex, captionTex;
    double                       textScale = 0;
    std::string                  caption;
    Time::steady_tp              captionAt;
    bool                         settledFrameOwed = true;
    PHLANIMVAR<float>            focus;
};

std::vector<SP<SCard>> g_cards;

class CPlaceholder : public Layout::ITarget {
  public:
    static SP<CPlaceholder> create(const std::string& token, const SP<SCard>& card) {
        auto t    = SP<CPlaceholder>(new CPlaceholder(token, card));
        t->m_self = t;
        return t;
    }

    using ITarget::setPositionGlobal;

    Layout::eTargetType type() override {
        return Layout::TARGET_TYPE_GROUP;
    }

    void setPositionGlobal(const Layout::STargetBox& box, uint8_t flags) override;

    PHLWINDOW window() const override {
        return nullptr;
    }
    bool floating() override {
        return false;
    }
    void setFloating(bool) override {
        ;
    }
    std::expected<Layout::SGeometryRequested, Layout::eGeometryFailure> desiredGeometry() override {
        return std::unexpected(Layout::GEOMETRY_NO_DESIRED);
    }
    std::optional<Vector2D> minSize() override {
        return std::nullopt;
    }
    std::optional<Vector2D> maxSize() override {
        return std::nullopt;
    }
    void damageEntire() override {
        ;
    }
    void warpPositionSize() override {
        ;
    }
    void onUpdateSpace() override {
        ;
    }

    const std::string& token() const {
        return m_token;
    }
    SP<ITarget> self() {
        return m_self.lock();
    }
    const CBox& box() const {
        return m_lastBox;
    }
    SP<SCard> card() const {
        return m_card.lock();
    }

  private:
    CPlaceholder(std::string token, const SP<SCard>& card) : m_token(std::move(token)), m_card(card) {
        ;
    }
    std::string m_token;
    WP<SCard>   m_card;
    bool        m_announced = false;
    CBox        m_lastBox;
};

struct SPlacement {
    bool                                 floating = false;
    Math::SExpressionVec2                size;
    std::optional<Math::SExpressionVec2> position;
};

struct SLaunch {
    std::string workspace, icon, name, appClass, scope, caption;
    bool        mars = false;
};

struct SReservation {
    std::string               token;
    SLaunch                   launch;
    SP<CPlaceholder>          target;
    WP<SCard>                 card;
    std::optional<SPlacement> floating;
    CBox                      floatArea;
    bool                      lost = false;
    std::optional<std::regex> claim;
    bool                      held = false;
    PHLWINDOWREF              focusedAtReserve;
    SP<CEventLoopTimer>       showTimer;

    PHLWORKSPACE workspace() const {
        if (held)
            return nullptr;
        if (target)
            return target->workspace();
        const auto CARD = card.lock();
        return CARD ? CARD->workspace.lock() : nullptr;
    }
    CBox box() const {
        if (target)
            return target->box();
        const auto CARD = card.lock();
        return CARD ? CARD->box : CBox{};
    }
};

std::vector<SReservation> g_reservations;
CHyprSignalListener       g_openEarlyListener;
CHyprSignalListener       g_workspaceRemovedListener;
CHyprSignalListener       g_stageListener;
UP<SEventLoopDoLaterLock> g_tidy;
UP<SEventLoopDoLaterLock> g_lostTidy;

void damageCard(const SCard& c) {
    if (c.box.empty())
        return;
    CBox b = c.box.copy().expand(std::ceil(c.box.w * 0.02) + 4);
    if (const auto WS = c.workspace.lock(); WS && WS->m_renderOffset)
        b.translate(WS->m_renderOffset->value());
    g_pHyprRenderer->damageBox(b);
}

struct SPresence {
    double scale;
    double alpha;
};

SPresence presence(const SCard& c, const Time::steady_tp& now) {
    static const double ARRIVE_MS = std::max(settleMs(FEEL_ENTER), settleMs(FEEL_FADE));
    const double        T         = sinceMs(c.bornAt, now);
    double              s         = FROM_SCALE + (1 - FROM_SCALE) * spring(FEEL_ENTER, T);
    double              a         = std::clamp(spring(FEEL_FADE, T), 0.0, 1.0);
    if (T >= ARRIVE_MS) {
        s = 1;
        a = 1;
    }
    if (c.leaveAt) {
        const double OUT = sinceMs(*c.leaveAt, now);
        const double T0  = sinceMs(c.bornAt, *c.leaveAt);
        const double S0  = T0 >= ARRIVE_MS ? 1 : FROM_SCALE + (1 - FROM_SCALE) * spring(FEEL_ENTER, T0);
        const double A0  = T0 >= ARRIVE_MS ? 1 : std::clamp(spring(FEEL_FADE, T0), 0.0, 1.0);
        s                = S0 + (FROM_SCALE - S0) * spring(FEEL_LEAVE, OUT);
        a                = OUT > LEAVE_LIMIT_MS ? 0 : A0 * (1 - std::clamp(spring(FEEL_FADE, OUT), 0.0, 1.0));
    }
    return {s, a};
}

double handoffAlpha(const SCard& c) {
    if (!c.claimed)
        return 1;
    const auto W = c.handoff.lock();
    if (!W || !W->mapped())
        return 0;
    return std::clamp(1.0 - W->presentation().alphaValue(Desktop::View::WINDOW_ALPHA_FADE), 0.0, 1.0);
}

bool animating(const SCard& c, const Time::steady_tp& now) {
    static const double ARRIVE_MS  = std::max(settleMs(FEEL_ENTER), settleMs(FEEL_FADE));
    static const double CAPTION_MS = settleMs(FEEL_FADE);
    if (c.leaveAt || c.claimed || c.focus->isBeingAnimated())
        return true;
    if (sinceMs(c.bornAt, now) < ARRIVE_MS)
        return true;
    return !c.caption.empty() && sinceMs(c.captionAt, now) < CAPTION_MS;
}

bool finished(const SCard& c, const Time::steady_tp& now) {
    if (c.claimed)
        return handoffAlpha(c) <= 0;
    return c.leaveAt && (sinceMs(*c.leaveAt, now) > LEAVE_LIMIT_MS && sinceMs(*c.leaveAt, now) > settleMs(FEEL_LEAVE));
}

void ensureStageListener();
void setHooks(bool cards, bool claims);
void setCloseHook(bool on);

struct SFocusHold {
    WP<SCard>           card;
    PHLWINDOWREF        previous;
    Time::steady_tp     since;
    std::optional<Time::steady_tp> takenAt;
    SP<CEventLoopTimer> retry;
};

SFocusHold              g_hold;
CHyprSignalListener     g_activeListener;
UP<SEventLoopDoLaterLock> g_holdTidy;
bool                    g_focusing = false;

void showFocus(SCard& c, bool on, bool instantly) {
    if (instantly)
        c.focus->setValueAndWarp(on ? 1.F : 0.F);
    else
        *c.focus = on ? 1.F : 0.F;
    ensureStageListener();
}

void focusWindow(const PHLWINDOW& w) {
    g_focusing = true;
    Desktop::focusState()->rawWindowFocus(w, Desktop::FOCUS_REASON_OTHER);
    g_focusing = false;
}

void stopHold() {
    if (g_hold.retry) {
        g_hold.retry->cancel();
        g_pEventLoopManager->removeTimer(g_hold.retry);
    }
    g_hold     = {};
    g_holdTidy = g_pEventLoopManager->doLaterLock([] {
        if (g_hold.card.lock())
            return;
        g_activeListener.reset();
        setCloseHook(false);
    });
}

void takeFocus();

void retryHoldIn(int ms) {
    if (!g_hold.retry) {
        g_hold.retry = makeShared<CEventLoopTimer>(std::nullopt, [](SP<CEventLoopTimer>, void*) { takeFocus(); }, nullptr);
        g_pEventLoopManager->addTimer(g_hold.retry);
    }
    g_hold.retry->updateTimeout(std::chrono::milliseconds(ms));
}

void takeFocus() {
    const auto CARD = g_hold.card.lock();
    if (!CARD || CARD->claimed || CARD->leaveAt)
        return stopHold();
    const bool WAS_TAKEN = g_hold.takenAt.has_value();
    if (!g_pInputManager->m_exclusiveKeyboardLSes.empty()) {
        if (sinceMs(g_hold.since, Time::steadyNow()) > LAYER_WAIT_MS)
            return stopHold();
        return retryHoldIn(RETRY_MS);
    }
    if (const auto NOW_FOCUSED = Desktop::focusState()->window())
        g_hold.previous = NOW_FOCUSED;
    focusWindow(nullptr);
    if (Desktop::focusState()->window())
        return retryHoldIn(RETRY_MS);
    g_hold.takenAt = Time::steadyNow();
    setCloseHook(true);
    if (!WAS_TAKEN)
        showFocus(*CARD, true, sinceMs(CARD->bornAt, *g_hold.takenAt) < 1);
}

bool userMovedFocus(Desktop::eFocusReason reason) {
    using namespace Desktop;
    constexpr uint32_t USER = FOCUS_REASON_KEYBIND | FOCUS_REASON_CLICK | FOCUS_REASON_DISPATCH_FOCUSWINDOW | FOCUS_REASON_DISPATCH_MOVEWINDOWINTOGROUP |
        FOCUS_REASON_WORKSPACE_CHANGE | FOCUS_REASON_TOGGLE_SPECIAL_WORKSPACE | FOCUS_REASON_SWITCH_TO_WINDOW_SOFT | FOCUS_REASON_SWITCH_TO_WINDOW_HARD;
    return reason & USER;
}

void onActive(const PHLWINDOW& w, Desktop::eFocusReason reason) {
    if (g_focusing || !w)
        return;
    const auto CARD = g_hold.card.lock();
    if (!CARD || CARD->claimed)
        return;
    const bool SETTLING = !g_hold.takenAt || sinceMs(*g_hold.takenAt, Time::steadyNow()) < SETTLE_MS;
    if (SETTLING && !userMovedFocus(reason)) {
        g_hold.previous = w;
        return retryHoldIn(0);
    }
    if (g_hold.takenAt)
        showFocus(*CARD, false, false);
    stopHold();
}

void holdFocus(const SP<SCard>& card) {
    if (const auto HELD = g_hold.card.lock(); HELD && HELD != card)
        showFocus(*HELD, false, false);
    stopHold();
    g_holdTidy.reset();
    g_hold.card     = card;
    g_hold.previous = Desktop::focusState()->window();
    g_hold.since    = Time::steadyNow();
    if (!g_activeListener)
        g_activeListener = Event::bus()->m_events.window.active.listen([](PHLWINDOW w, Desktop::eFocusReason reason) { onActive(w, reason); });
    takeFocus();
}

void letFocusGo(const SP<SCard>& card, bool restore) {
    if (!card || g_hold.card.lock() != card)
        return;
    const auto PREV  = g_hold.previous.lock();
    const bool TAKEN = g_hold.takenAt.has_value();
    stopHold();
    if (restore && TAKEN && !Desktop::focusState()->window() && validMapped(PREV) && PREV->m_workspace && PREV->m_workspace->visible())
        focusWindow(PREV);
}

void CPlaceholder::setPositionGlobal(const Layout::STargetBox& box, uint8_t flags) {
    ITarget::setPositionGlobal(box, flags);
    if (!m_space || !m_space->workspace() || m_box.logicalBox.empty())
        return;
    const auto B = m_box.visualBox.empty() ? windowBoxFor(m_box.logicalBox, m_space) : m_box.visualBox;
    if (m_announced && B == m_lastBox)
        return;
    post(std::format("{},{},{},tiled", m_announced ? "moved" : "reserved", m_token, boxText(B)));
    m_announced = true;
    m_lastBox   = B;
    if (const auto CARD = m_card.lock()) {
        damageCard(*CARD);
        CARD->box       = B;
        CARD->workspace = m_space->workspace();
        damageCard(*CARD);
    }
}

SReservation* find(const std::string& token) {
    for (auto& r : g_reservations)
        if (r.token == token)
            return &r;
    return nullptr;
}

SP<SCard> cardFor(const std::string& token) {
    for (const auto& c : g_cards)
        if (c->token == token && !c->leaveAt && !c->claimed)
            return c;
    return nullptr;
}

void startLeaving(const SP<SCard>& card) {
    if (!card || card->leaveAt || card->claimed)
        return;
    card->leaveAt = Time::steadyNow();
    ensureStageListener();
    damageCard(*card);
}

void liftOpenStyle(const SCard& c) {
    if (const auto W = c.claimed ? c.handoff.lock() : nullptr)
        W->m_ruleApplicator->animationStyle().unset(Desktop::Types::PRIORITY_SET_PROP);
}

void dropCard(const SP<SCard>& card) {
    if (!card)
        return;
    damageCard(*card);
    std::erase(g_cards, card);
}

void stopShowTimer(SReservation& r) {
    if (!r.showTimer)
        return;
    r.showTimer->cancel();
    g_pEventLoopManager->removeTimer(r.showTimer);
    r.showTimer.reset();
}

bool placedAny() {
    return std::ranges::any_of(g_reservations, [](const auto& r) { return !r.held; });
}

void drop(const std::string& token, bool relayout) {
    const auto IT = std::ranges::find_if(g_reservations, [&](const auto& r) { return r.token == token; });
    if (IT == g_reservations.end())
        return;
    stopShowTimer(*IT);
    const auto TARGET = IT->target;
    const auto CARD   = IT->card.lock();
    const bool PLACED = TARGET ? TARGET->space() && TARGET->workspace() : !!IT->workspace();
    g_reservations.erase(IT);
    letFocusGo(CARD, relayout);
    if (relayout && PLACED) {
        if (TARGET)
            g_layoutManager->removeTarget(TARGET->self());
        startLeaving(CARD);
    } else
        dropCard(CARD);
    post("released," + token);
    setHooks(!g_cards.empty(), placedAny());
}

bool isDwindle(const Layout::ITiledAlgorithm* algo) {
    return algo && std::string{typeid(*algo).name()}.contains("CDwindleAlgorithm");
}

bool isDwindle(const SP<Layout::CSpace>& space) {
    return space && space->algorithm() && isDwindle(space->algorithm()->tiledAlgo().get());
}

void* findFunction(const std::string& name, const std::string& demangledPrefix) {
    void* found = nullptr;
    for (const auto& f : HyprlandAPI::findFunctionsByName(PHANDLE, name)) {
        if (f.demangled.rfind(demangledPrefix, 0) != 0)
            continue;
        if (found)
            throw std::runtime_error("[mars-hyprskeleton] " + name + " is ambiguous");
        found = f.address;
    }
    if (!found)
        throw std::runtime_error("[mars-hyprskeleton] " + name + " not found");
    return found;
}

using UpdateTiledAlgoFn = void (*)(Layout::CAlgorithm*, UP<Layout::ITiledAlgorithm>&&);
using RenderWindowsFn   = void (*)(Render::IHyprRenderer*, Render::CRenderContext&, PHLMONITOR, PHLWORKSPACE, const Time::steady_tp&, Render::eSceneMode);
using CommitWindowFn    = void (*)(Desktop::View::CWindow*, bool);
using PredictSizeFn     = std::optional<Vector2D> (*)(Layout::CLayoutManager*);
using SetGradientFn     = void (*)(CAnimatedDecorationGradient*, const Config::CGradientValueData&, bool);
using BorderDrawFn      = void (*)(CHyprBorderDecoration*, Render::CRenderContext&, PHLMONITOR, float const&, const Render::SWindowRenderPresentation&);
using CloseWindowFn     = Config::Actions::ActionResult (*)(std::optional<PHLWINDOW>);
using RenderFadeoutsFn  = void (*)(Render::IHyprRenderer*, Render::CRenderContext&, PHLMONITOR, Desktop::eFadeoutPlane, PHLWORKSPACE, Render::eSceneMode);

CFunctionHook*          g_updateTiledAlgoHook = nullptr;
CFunctionHook*          g_renderWindowsHook   = nullptr;
CFunctionHook*          g_commitWindowHook    = nullptr;
CFunctionHook*          g_predictSizeHook     = nullptr;
CFunctionHook*          g_setGradientHook     = nullptr;
CFunctionHook*          g_borderDrawHook      = nullptr;
CFunctionHook*          g_closeWindowHook     = nullptr;
CFunctionHook*          g_renderFadeoutsHook  = nullptr;
UP<SEventLoopDoLaterLock> g_snapTidy;
Desktop::View::CWindow* g_committing          = nullptr;

void onUpdateTiledAlgo(Layout::CAlgorithm* self, UP<Layout::ITiledAlgorithm>&& algo) {
    if (!isDwindle(algo.get())) {
        std::vector<std::string> leaving;
        for (const auto& r : g_reservations)
            if (r.target && r.target->space() && r.target->space()->algorithm().get() == self)
                leaving.push_back(r.token);
        for (const auto& t : leaving)
            drop(t, true);
    }
    reinterpret_cast<UpdateTiledAlgoFn>(g_updateTiledAlgoHook->m_original)(self, std::move(algo));
}

PHLWINDOWREF g_snapping;

bool ownedBy(const CAnimatedDecorationGradient* gradient, const PHLWINDOW& w) {
    const auto DECO = w ? w->presentation().decoration(DECORATION_BORDER) : nullptr;
    if (!DECO)
        return false;
    const auto* AT    = rc<const char*>(gradient);
    const auto* START = rc<const char*>(DECO.get());
    return AT >= START && AT < START + sizeof(CHyprBorderDecoration);
}

void onSetGradient(CAnimatedDecorationGradient* self, const Config::CGradientValueData& gradient, bool transition) {
    reinterpret_cast<SetGradientFn>(g_setGradientHook->m_original)(self, gradient, transition && !ownedBy(self, g_snapping.lock()));
}

bool cardDrawsBorderOf(const IHyprWindowDecoration* deco) {
    for (const auto& c : g_cards) {
        if (!c->claimed || handoffAlpha(*c) <= 0)
            continue;
        if (const auto W = c->handoff.lock(); W && W->presentation().decoration(DECORATION_BORDER).get() == deco)
            return true;
    }
    return false;
}

bool handingOff() {
    return std::ranges::any_of(g_cards, [](const auto& c) { return c->claimed; });
}

void onBorderDraw(CHyprBorderDecoration* self, Render::CRenderContext& ctx, PHLMONITOR mon, float const& a, const Render::SWindowRenderPresentation& presentation) {
    if (cardDrawsBorderOf(self))
        return;
    reinterpret_cast<BorderDrawFn>(g_borderDrawHook->m_original)(self, ctx, mon, a, presentation);
}

SP<SCard> cardHoldingFocus() {
    const auto CARD = g_hold.card.lock();
    if (!CARD || !g_hold.takenAt || CARD->claimed || CARD->leaveAt || Desktop::focusState()->window())
        return nullptr;
    return CARD;
}

Config::Actions::ActionResult onCloseWindow(std::optional<PHLWINDOW> window) {
    if (const auto CARD = window ? nullptr : cardHoldingFocus(); CARD && find(CARD->token)) {
        const auto TOKEN = CARD->token;
        drop(TOKEN, true);
        post("cancelled," + TOKEN);
        return {};
    }
    return reinterpret_cast<CloseWindowFn>(g_closeWindowHook->m_original)(std::move(window));
}

PHLWORKSPACE predictedWorkspace() {
    const auto MON = Desktop::focusState()->monitor();
    if (!MON || !MON->m_activeWorkspace)
        return nullptr;
    return MON->m_activeSpecialWorkspace ? MON->m_activeSpecialWorkspace : MON->m_activeWorkspace;
}

std::string cgroupOf(pid_t pid) {
    if (pid <= 0)
        return "";
    std::ifstream in(std::format("/proc/{}/cgroup", pid));
    std::string   line;
    while (std::getline(in, line))
        if (line.starts_with("0::"))
            return line.substr(3);
    return "";
}

struct SNewWindow {
    std::string                appClass;
    pid_t                      pid = -1;
    std::optional<std::string> cgroup;
};

bool launchedBy(const SReservation& r, SNewWindow& w) {
    if (!r.claim)
        return false;
    if (std::regex_search(w.appClass, *r.claim))
        return true;
    if (r.launch.scope.empty())
        return false;
    if (!w.cgroup)
        w.cgroup = cgroupOf(w.pid);
    return std::ranges::any_of(std::views::split(*w.cgroup, '/'), [&](const auto& part) { return std::string_view{part} == r.launch.scope; });
}

void onCommitWindow(Desktop::View::CWindow* self, bool initial) {
    const auto PREV = g_committing;
    if (initial)
        g_committing = self;
    reinterpret_cast<CommitWindowFn>(g_commitWindowHook->m_original)(self, initial);
    g_committing = PREV;
}

std::optional<Vector2D> onPredictSize(Layout::CLayoutManager* self) {
    if (g_committing) {
        SNewWindow facts{.appClass = g_committing->backend().metadata().appID, .pid = g_committing->backend().pid(), .cgroup = std::nullopt};
        const auto WS = predictedWorkspace();
        for (const auto& r : g_reservations) {
            if (!r.target || r.target->workspace() != WS || r.target->box().empty() || !launchedBy(r, facts))
                continue;
            return r.target->box().size() - Vector2D{2.0 * borderSize(), 2.0 * borderSize()};
        }
    }
    return reinterpret_cast<PredictSizeFn>(g_predictSizeHook->m_original)(self);
}

void drawCards(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode, bool floating);
void refreshFloating();
void drawHandoffBorders(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode);

void onRenderWindows(Render::IHyprRenderer* self, Render::CRenderContext& ctx, PHLMONITOR mon, PHLWORKSPACE ws, const Time::steady_tp& time, Render::eSceneMode mode) {
    if (mon && ws && !g_cards.empty())
        drawCards(ctx, mon, ws, mode, false);
    reinterpret_cast<RenderWindowsFn>(g_renderWindowsHook->m_original)(self, ctx, mon, ws, time, mode);
    if (mon && ws && !g_cards.empty())
        drawHandoffBorders(ctx, mon, ws, mode);
}

void onRenderFadeouts(Render::IHyprRenderer* self, Render::CRenderContext& ctx, PHLMONITOR mon, Desktop::eFadeoutPlane plane, PHLWORKSPACE ws, Render::eSceneMode mode) {
    reinterpret_cast<RenderFadeoutsFn>(g_renderFadeoutsHook->m_original)(self, ctx, mon, plane, ws, mode);
    if (plane != Desktop::FADEOUT_PLANE_WINDOW_TILED || !mon || !ws || g_cards.empty())
        return;
    refreshFloating();
    drawCards(ctx, mon, ws, mode, true);
}

std::unordered_map<CFunctionHook*, bool> g_hooked;

void setHook(CFunctionHook* hook, bool on) {
    if (!hook || g_hooked[hook] == on)
        return;
    g_hooked[hook] = on ? hook->hook() : !hook->unhook();
}

void setCloseHook(bool on) {
    setHook(g_closeWindowHook, on);
}

void setHooks(bool cards, bool claims) {
    if (cards) {
        setHook(g_renderWindowsHook, true);
        setHook(g_renderFadeoutsHook, true);
    }
    if (claims) {
        setHook(g_commitWindowHook, true);
        setHook(g_predictSizeHook, true);
    }
    if (cards && claims)
        return;
    g_tidy = g_pEventLoopManager->doLaterLock([] {
        if (g_cards.empty()) {
            setHook(g_renderWindowsHook, false);
            setHook(g_renderFadeoutsHook, false);
        }
        if (!handingOff())
            setHook(g_borderDrawHook, false);
        if (!placedAny()) {
            setHook(g_commitWindowHook, false);
            setHook(g_predictSizeHook, false);
        }
    });
}

SP<Hyprgraphics::CCairoSurface> rasterIcon(const std::string& path, double scale) {
    const int PX = std::max(1, sc<int>(std::round(ICON_PX * scale)));
    if (path.empty() || access(path.c_str(), R_OK) != 0)
        return nullptr;
    Hyprgraphics::CImage image(path, Vector2D{sc<double>(PX), sc<double>(PX)});
    if (!image.success() || !image.cairoSurface() || !image.cairoSurface()->cairo())
        return nullptr;
    const auto SRC  = image.cairoSurface();
    const auto SIZE = SRC->size();
    if (SIZE.x < 1 || SIZE.y < 1)
        return nullptr;
    auto*        out = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, PX, PX);
    auto*        cr  = cairo_create(out);
    const double K   = std::min(PX / SIZE.x, PX / SIZE.y);
    cairo_translate(cr, (PX - SIZE.x * K) / 2, (PX - SIZE.y * K) / 2);
    cairo_scale(cr, K, K);
    cairo_set_source_surface(cr, SRC->cairo(), 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_GOOD);
    cairo_paint(cr);
    cairo_destroy(cr);
    cairo_surface_flush(out);
    return makeShared<Hyprgraphics::CCairoSurface>(out);
}

std::string firstLetter(const std::string& name) {
    if (name.empty())
        return "";
    const auto LEAD = sc<unsigned char>(name[0]);
    if (LEAD < 0x80)
        return std::string(1, sc<char>(std::toupper(LEAD)));
    const size_t LEN = LEAD >= 0xF0 ? 4 : LEAD >= 0xE0 ? 3 : 2;
    return name.substr(0, LEN);
}

CBox scaledAbout(const CBox& b, double s) {
    return {b.x + b.w * (1 - s) / 2, b.y + b.h * (1 - s) / 2, b.w * s, b.h * s};
}

CBox toLocal(const CBox& global, const PHLMONITOR& mon) {
    return global.copy().translate(-mon->m_position).scale(mon->m_scale).round();
}

CBox pixelBox(const Vector2D& topLeft, const Vector2D& size) {
    return {std::round(topLeft.x), std::round(topLeft.y), std::round(size.x), std::round(size.y)};
}

void addTexture(Render::CRenderContext& ctx, const SP<Render::ITexture>& tex, const CBox& box, double alpha) {
    if (!tex || box.empty() || alpha <= 0)
        return;
    CTexPassElement::SRenderData data;
    data.tex = tex;
    data.box = box;
    data.a   = alpha;
    Render::IHyprRenderer::addPassElement(ctx, makeUnique<CTexPassElement>(std::move(data)));
}

void ensureTextures(SCard& c, double scale) {
    if (c.textScale != scale) {
        c.letterTex.reset();
        c.captionTex.reset();
        c.textScale = scale;
    }
    const auto FONT = cfg.font->value();
    if (!c.iconPixels && !c.letter.empty() && !c.letterTex)
        c.letterTex = g_pHyprRenderer->renderText(c.letter, colorOf(cfg.fg, 1), sc<int>(std::round(LETTER_PX * scale)), false, FONT, 0, 500);
    if (c.iconPixels && !c.iconTex)
        c.iconTex = g_pHyprRenderer->createTexture(c.iconPixels->cairo());
    if (!c.caption.empty() && !c.captionTex)
        c.captionTex = g_pHyprRenderer->renderText(c.caption, colorOf(cfg.fg, 1), sc<int>(std::round(CAPTION_PX * scale)), false, FONT,
                                                   sc<int>(std::max(1.0, (c.box.w - 48) * scale)));
}

bool shownOn(const PHLWORKSPACE& cardWs, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode) {
    if (cardWs == ws)
        return true;
    if (mode != Render::eSceneMode::MONITOR || cardWs->m_monitor.lock() != mon)
        return false;
    if (ws->type() == Workspace::eWorkspaceType::SPECIAL || cardWs->type() == Workspace::eWorkspaceType::SPECIAL)
        return false;
    return cardWs->visible() || cardWs->m_renderOffset->isBeingAnimated() || cardWs->m_alpha->isBeingAnimated();
}

struct SShape {
    double power, inner, outer, border;
};

SShape shape() {
    static auto  PROUNDING      = CConfigValue<Config::INTEGER>("decoration:rounding");
    static auto  PROUNDINGPOWER = CConfigValue<Config::FLOAT>("decoration:rounding_power");
    const double POWER          = std::clamp(sc<double>(*PROUNDINGPOWER), 1.0, 10.0);
    const double INNER          = *PROUNDING * (POWER / 2.0);
    const double BORDER         = borderSize();
    return {POWER, INNER, INNER > 0 ? INNER + BORDER - BORDER * (M_SQRT2 - 1) * std::max(2.0 - POWER, 0.0) : 0, BORDER};
}

void drawBorder(Render::CRenderContext& ctx, const SCard& c, const PHLMONITOR& mon, const PHLWORKSPACE& cardWs, const SPresence& p) {
    static auto PACTIVE   = CConfigValue<Config::IComplexConfigValue>("general:col.active_border");
    static auto PINACTIVE = CConfigValue<Config::IComplexConfigValue>("general:col.inactive_border");
    const auto  SHAPE     = shape();
    const auto  ALPHA     = p.alpha * cardWs->m_alpha->value();
    const auto  INSIDE    = toLocal(scaledAbout(c.box.copy().translate(cardWs->m_renderOffset->value()).expand(-SHAPE.border), p.scale), mon);
    if (SHAPE.border <= 0 || ALPHA <= 0.001 || INSIDE.w < 1 || INSIDE.h < 1)
        return;
    CBorderPassElement::SBorderData edge;
    edge.box           = INSIDE;
    edge.grad1         = *sc<Config::CGradientValueData*>(PINACTIVE.ptr());
    edge.grad2         = *sc<Config::CGradientValueData*>(PACTIVE.ptr());
    edge.hasGrad2      = true;
    edge.lerp          = std::clamp(c.focus->value(), 0.F, 1.F);
    if (const auto W = c.claimed ? c.handoff.lock() : nullptr) {
        edge.grad1 = W->m_ruleApplicator->inactiveBorderColor().valueOr(edge.grad1);
        edge.grad2 = W->m_ruleApplicator->activeBorderColor().valueOr(edge.grad2);
        edge.lerp  = W == Desktop::focusState()->window() ? 1.F : 0.F;
    }
    edge.round         = sc<int>(SHAPE.inner * p.scale * mon->m_scale);
    edge.outerRound    = sc<int>(SHAPE.outer * p.scale * mon->m_scale);
    edge.roundingPower = SHAPE.power;
    edge.borderSize    = sc<int>(SHAPE.border);
    edge.a             = ALPHA;
    Render::IHyprRenderer::addPassElement(ctx, makeUnique<CBorderPassElement>(edge));
}

void drawCard(Render::CRenderContext& ctx, SCard& c, const PHLMONITOR& mon, const PHLWORKSPACE& cardWs, const Time::steady_tp& now) {
    const auto P     = presence(c, now);
    const auto ALPHA = P.alpha * handoffAlpha(c) * cardWs->m_alpha->value();
    if (ALPHA <= 0.001 || c.box.empty())
        return;

    const double SCALE  = mon->m_scale;
    const auto   SHAPE  = shape();
    const double POWER  = SHAPE.power;
    const CBox   GLOBAL = scaledAbout(c.box.copy().translate(cardWs->m_renderOffset->value()), P.scale);
    const CBox   BOX    = toLocal(GLOBAL, mon);
    const double ROUND  = SHAPE.outer * P.scale * SCALE;

    CRectPassElement::SRectData rect;
    rect.box           = BOX;
    rect.color         = colorOf(cfg.bg, cfg.glassAlpha->value() * ALPHA);
    rect.round         = sc<int>(std::round(ROUND));
    rect.roundingPower = POWER;
    static auto PXRAY  = CConfigValue<Config::INTEGER>("decoration:blur:xray");
    rect.blur          = true;
    rect.xray          = !c.floating || *PXRAY;
    rect.blurA         = ALPHA;
    Render::IHyprRenderer::addPassElement(ctx, makeUnique<CRectPassElement>(rect));

    if (!c.claimed)
        drawBorder(ctx, c, mon, cardWs, P);

    ensureTextures(c, SCALE);

    const double S        = P.scale;
    const double GROUP_H  = ICON_PX + CAPTION_GAP + CAPTION_PX * CAPTION_LINE;
    const auto   CENTER   = GLOBAL.middle();
    const auto   ICON_AT  = (Vector2D{CENTER.x - ICON_PX * S / 2, CENTER.y - GROUP_H * S / 2} - mon->m_position) * SCALE;
    const CBox   ICON_LOC = pixelBox(ICON_AT, Vector2D{ICON_PX, ICON_PX} * S * SCALE);

    if (c.iconTex)
        addTexture(ctx, c.iconTex, ICON_LOC, ALPHA);
    else if (!c.letter.empty()) {
        CRectPassElement::SRectData tile;
        tile.box           = ICON_LOC;
        tile.color         = colorOf(cfg.fg, TILE_A * ALPHA);
        tile.round         = sc<int>(std::round(TILE_RADIUS * S * SCALE));
        tile.roundingPower = POWER;
        Render::IHyprRenderer::addPassElement(ctx, makeUnique<CRectPassElement>(tile));
        if (c.letterTex) {
            const auto SZ = c.letterTex->m_size * S;
            addTexture(ctx, c.letterTex, pixelBox(ICON_LOC.middle() - SZ / 2, SZ), ALPHA);
        }
    }

    if (c.captionTex && !c.mars) {
        const double CAP_A = CAPTION_A * std::clamp(spring(FEEL_FADE, sinceMs(c.captionAt, now)), 0.0, 1.0);
        const auto   SZ    = c.captionTex->m_size * S;
        const double LINE  = CAPTION_PX * CAPTION_LINE * S * SCALE;
        const double TOP   = ICON_LOC.y + ICON_LOC.h + CAPTION_GAP * S * SCALE;
        addTexture(ctx, c.captionTex, pixelBox(Vector2D{ICON_LOC.middle().x - SZ.x / 2, TOP + (LINE - SZ.y) / 2}, SZ), ALPHA * CAP_A);
    }
}

void drawCards(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode, bool floating) {
    const auto NOW = Time::steadyNow();
    for (const auto& c : g_cards) {
        const auto CARD_WS = c->workspace.lock();
        if (c->floating == floating && CARD_WS && shownOn(CARD_WS, mon, ws, mode))
            drawCard(ctx, *c, mon, CARD_WS, NOW);
    }
}

void drawHandoffBorders(Render::CRenderContext& ctx, const PHLMONITOR& mon, const PHLWORKSPACE& ws, Render::eSceneMode mode) {
    const auto NOW = Time::steadyNow();
    for (const auto& c : g_cards) {
        const auto CARD_WS = c->workspace.lock();
        if (c->claimed && handoffAlpha(*c) > 0 && CARD_WS && shownOn(CARD_WS, mon, ws, mode))
            drawBorder(ctx, *c, mon, CARD_WS, presence(*c, NOW));
    }
}

void afterFrame() {
    const auto NOW = Time::steadyNow();
    bool       any = false;
    for (const auto& c : g_cards) {
        if (animating(*c, NOW)) {
            damageCard(*c);
            c->settledFrameOwed = true;
            any                 = true;
        } else if (c->settledFrameOwed) {
            damageCard(*c);
            c->settledFrameOwed = false;
        }
    }
    const auto BEFORE = g_cards.size();
    std::erase_if(g_cards, [&](const SP<SCard>& c) {
        if (!finished(*c, NOW))
            return false;
        liftOpenStyle(*c);
        return true;
    });
    if (g_cards.size() != BEFORE)
        setHooks(!g_cards.empty(), placedAny());
    if (!any)
        g_tidy = g_pEventLoopManager->doLaterLock([] {
            const auto NOW = Time::steadyNow();
            if (std::ranges::none_of(g_cards, [&](const auto& c) { return animating(*c, NOW) || c->settledFrameOwed; }))
                g_stageListener.reset();
            if (g_cards.empty()) {
                setHook(g_renderWindowsHook, false);
                setHook(g_renderFadeoutsHook, false);
            }
            if (!handingOff())
                setHook(g_borderDrawHook, false);
            if (!placedAny()) {
                setHook(g_commitWindowHook, false);
                setHook(g_predictSizeHook, false);
            }
        });
}

void ensureStageListener() {
    if (!g_stageListener)
        g_stageListener = Event::bus()->m_events.render.stage.listen([](const Event::SRenderStageEvent& e) {
            if (e.stage == RENDER_POST)
                afterFrame();
        });
    for (const auto& c : g_cards)
        damageCard(*c);
}

PHLWORKSPACE workspaceNamed(const std::string& name) {
    if (!name.empty()) {
        const auto TARGET = State::Workspace::resolver()->getWorkspaceTargetFromString(name);
        return TARGET.valid() ? State::Workspace::state()->find(TARGET) : nullptr;
    }
    const auto MON = Desktop::focusState()->monitor();
    if (!MON)
        return nullptr;
    return MON->m_activeSpecialWorkspace ? MON->m_activeSpecialWorkspace : MON->m_activeWorkspace;
}

std::string stringArg(lua_State* L, int idx) {
    if (lua_gettop(L) < idx || lua_isnil(L, idx))
        return "";
    const char* s = lua_tolstring(L, idx, nullptr);
    return s ? s : "";
}

int fail(lua_State* L, const std::string& why) {
    lua_pushboolean(L, 0);
    lua_pushstring(L, why.c_str());
    return 2;
}

int ok(lua_State* L) {
    lua_pushboolean(L, 1);
    return 1;
}

struct SRuleEngines : Desktop::Rule::IRule {
    static Desktop::Rule::IMatchEngine* of(Desktop::Rule::IRule& rule, Desktop::Rule::eRuleProperty prop) {
        auto&      engines = rule.*(&SRuleEngines::m_matchEngines);
        const auto IT      = engines.find(prop);
        return IT == engines.end() ? nullptr : IT->second.get();
    }
};

struct SStaticRules {
    std::optional<bool>                  floating, fullscreen, maximize, pseudo, center;
    std::optional<int>                   fullscreenInternal, fullscreenClient;
    std::optional<Math::SExpressionVec2> size, position;
    std::string                          monitor, workspace, group;
    bool                                 reshaped = false;
};

template <typename T>
bool readEffect(const Desktop::Rule::SWindowRuleEffect& e, T& out) {
    const auto* V = std::get_if<T>(&e.value);
    if (V)
        out = *V;
    return V;
}

bool applyEffect(SStaticRules& s, const Desktop::Rule::SWindowRuleEffect& e) {
    using namespace Desktop::Rule;
    bool                  flag = false;
    Math::SExpressionVec2 expr;
    std::string           text;
    switch (e.key) {
        case WINDOW_RULE_EFFECT_FLOAT:
        case WINDOW_RULE_EFFECT_TILE:
            if (!readEffect(e, flag))
                return false;
            s.floating = e.key == WINDOW_RULE_EFFECT_FLOAT ? flag : !flag;
            return true;
        case WINDOW_RULE_EFFECT_FULLSCREEN: return readEffect(e, flag) && (s.fullscreen = flag, true);
        case WINDOW_RULE_EFFECT_MAXIMIZE: return readEffect(e, flag) && (s.maximize = flag, true);
        case WINDOW_RULE_EFFECT_PSEUDO: return readEffect(e, flag) && (s.pseudo = flag, true);
        case WINDOW_RULE_EFFECT_FULLSCREENSTATE: {
            SFullscreenStateRule fs;
            if (!readEffect(e, fs))
                return false;
            s.fullscreenInternal = fs.internal;
            if (fs.client)
                s.fullscreenClient = *fs.client;
            return true;
        }
        case WINDOW_RULE_EFFECT_MOVE:
            if (!readEffect(e, expr))
                return false;
            s.center.reset();
            s.position = expr.empty() ? std::nullopt : std::optional{expr};
            return true;
        case WINDOW_RULE_EFFECT_SIZE:
            if (!readEffect(e, expr))
                return false;
            s.size = expr.empty() ? std::nullopt : std::optional{expr};
            return true;
        case WINDOW_RULE_EFFECT_CENTER:
            if (!readEffect(e, flag))
                return false;
            s.position.reset();
            s.center = flag;
            return true;
        case WINDOW_RULE_EFFECT_MONITOR: return readEffect(e, s.monitor);
        case WINDOW_RULE_EFFECT_WORKSPACE: return readEffect(e, s.workspace);
        case WINDOW_RULE_EFFECT_GROUP: return readEffect(e, s.group);
        case WINDOW_RULE_EFFECT_BORDER_SIZE:
        case WINDOW_RULE_EFFECT_DECORATE:
        case WINDOW_RULE_EFFECT_MIN_SIZE:
        case WINDOW_RULE_EFFECT_MAX_SIZE: s.reshaped = true; return true;
        default: return true;
    }
}

bool placesWindow(Desktop::Rule::CWindowRuleEffectContainer::storageType e) {
    using namespace Desktop::Rule;
    switch (e) {
        case WINDOW_RULE_EFFECT_FLOAT:
        case WINDOW_RULE_EFFECT_TILE:
        case WINDOW_RULE_EFFECT_FULLSCREEN:
        case WINDOW_RULE_EFFECT_MAXIMIZE:
        case WINDOW_RULE_EFFECT_FULLSCREENSTATE:
        case WINDOW_RULE_EFFECT_PSEUDO:
        case WINDOW_RULE_EFFECT_MONITOR:
        case WINDOW_RULE_EFFECT_WORKSPACE:
        case WINDOW_RULE_EFFECT_GROUP: return true;
        default: return false;
    }
}

bool shapesFloat(Desktop::Rule::CWindowRuleEffectContainer::storageType e) {
    using namespace Desktop::Rule;
    switch (e) {
        case WINDOW_RULE_EFFECT_MOVE:
        case WINDOW_RULE_EFFECT_SIZE:
        case WINDOW_RULE_EFFECT_CENTER:
        case WINDOW_RULE_EFFECT_BORDER_SIZE:
        case WINDOW_RULE_EFFECT_DECORATE:
        case WINDOW_RULE_EFFECT_MIN_SIZE:
        case WINDOW_RULE_EFFECT_MAX_SIZE: return true;
        default: return false;
    }
}

std::string propName(uint32_t mask) {
    for (const auto& NAME : Desktop::Rule::allMatchPropStrings())
        if (const auto P = Desktop::Rule::matchPropFromString(NAME); P && (mask & *P))
            return std::string{NAME};
    return "an unknown property";
}

std::string tagName(std::string tag) {
    if (tag.starts_with('+') || tag.starts_with('-'))
        tag.erase(0, 1);
    if (tag.ends_with('*'))
        tag.pop_back();
    return tag;
}

struct SRuleWalk {
    std::string           appClass;
    PHLWORKSPACE          ws;
    bool                  focused = false;
    bool                  tagged  = false;
    CTagKeeper            tags;
    std::set<std::string> unsureTags;
    SStaticRules          rules;
    std::string           unsurePlace, unsureShape, unreadable;
};

enum eWalk : uint8_t {
    WALK_FIRST = 0,
    WALK_RECHECK,
    WALK_MAYBE_RECHECK,
};

enum eVerdict : uint8_t {
    VERDICT_NO = 0,
    VERDICT_YES,
    VERDICT_UNSURE,
};

eVerdict verdict(SRuleWalk& walk, const SP<Desktop::Rule::CWindowRule>& rule, uint32_t mask, std::string& why) {
    using namespace Desktop::Rule;
    constexpr uint32_t KNOWN = RULE_PROP_CLASS | RULE_PROP_INITIAL_CLASS | RULE_PROP_ON_WORKSPACE | RULE_PROP_TAG;
    if (mask & (RULE_PROP_TITLE | RULE_PROP_INITIAL_TITLE))
        return VERDICT_NO;
    if (((mask & RULE_PROP_CLASS) && !rule->matches(RULE_PROP_CLASS, walk.appClass)) ||
        ((mask & RULE_PROP_INITIAL_CLASS) && !rule->matches(RULE_PROP_INITIAL_CLASS, walk.appClass)))
        return VERDICT_NO;
    if (mask & RULE_PROP_ON_WORKSPACE) {
        auto* engine = SRuleEngines::of(*rule, RULE_PROP_ON_WORKSPACE);
        if (!engine || !engine->match(walk.ws))
            return VERDICT_NO;
    }
    bool unsureTag = false;
    if (mask & RULE_PROP_TAG) {
        auto* engine = SRuleEngines::of(*rule, RULE_PROP_TAG);
        if (!engine)
            return VERDICT_NO;
        const bool NOW = engine->match(walk.tags);
        for (const auto& t : walk.unsureTags) {
            for (const auto* op : {"+", "-"}) {
                auto other = walk.tags;
                other.applyTag(op + t, true);
                unsureTag = unsureTag || engine->match(other) != NOW;
            }
        }
        if (!NOW && !unsureTag)
            return VERDICT_NO;
    }
    if (mask & ~KNOWN)
        why = propName(mask & ~KNOWN);
    else if (unsureTag)
        why = "a tag another rule may set";
    else if ((mask & RULE_PROP_ON_WORKSPACE) && !walk.focused)
        why = "workspace";
    else
        return VERDICT_YES;
    return VERDICT_UNSURE;
}

void walkRules(SRuleWalk& walk, eWalk pass) {
    using namespace Desktop::Rule;
    size_t index = 0;
    for (const auto& r : ruleEngine()->rules()) {
        ++index;
        if (r->type() != RULE_TYPE_WINDOW || r->isExecRule() || !r->isEnabled())
            continue;
        const auto RULE = reinterpretPointerCast<CWindowRule>(r);
        const auto MASK = RULE->getPropertiesMask();
        if (!MASK || (pass != WALK_FIRST && !(MASK & RULE_PROP_TAG)))
            continue;
        std::string why;
        auto        v     = verdict(walk, RULE, MASK, why);
        const auto  LABEL = RULE->name().empty() ? std::format("#{}", index) : RULE->name();
        if (v == VERDICT_NO)
            continue;
        if (v == VERDICT_YES && pass == WALK_MAYBE_RECHECK) {
            v   = VERDICT_UNSURE;
            why = "a tag another rule may set";
        }
        if (v == VERDICT_UNSURE) {
            const auto WHY = std::format("rule {} matches on {}", LABEL, why);
            for (const auto& e : RULE->effects()) {
                if (placesWindow(e.key) && walk.unsurePlace.empty())
                    walk.unsurePlace = WHY;
                if (shapesFloat(e.key) && walk.unsureShape.empty())
                    walk.unsureShape = WHY;
                if (const auto* TAG = std::get_if<std::string>(&e.value); TAG && e.key == WINDOW_RULE_EFFECT_TAG && pass == WALK_FIRST)
                    walk.unsureTags.insert(tagName(*TAG));
            }
            continue;
        }
        for (const auto& e : RULE->effects()) {
            if (!applyEffect(walk.rules, e) && walk.unreadable.empty())
                walk.unreadable = std::format("rule {} is unreadable", LABEL);
            if (const auto* TAG = std::get_if<std::string>(&e.value); TAG && e.key == WINDOW_RULE_EFFECT_TAG && pass == WALK_FIRST) {
                walk.tags.applyTag(*TAG, true);
                walk.tagged = true;
            }
        }
    }
}

std::expected<SPlacement, std::string> placementFor(const std::string& appClass, const PHLWORKSPACE& ws) {
    SRuleWalk walk;
    walk.appClass = appClass;
    walk.ws       = ws;
    walk.focused  = ws == predictedWorkspace();
    walkRules(walk, WALK_FIRST);
    if (walk.tagged)
        walkRules(walk, WALK_RECHECK);
    else if (!walk.unsureTags.empty())
        walkRules(walk, WALK_MAYBE_RECHECK);
    const auto& s = walk.rules;
    if (!walk.unreadable.empty())
        return std::unexpected(walk.unreadable);
    if (!walk.unsurePlace.empty())
        return std::unexpected(walk.unsurePlace);
    if (s.fullscreen.value_or(false) || s.maximize.value_or(false) || s.fullscreenInternal.value_or(0) || s.fullscreenClient.value_or(0))
        return std::unexpected("fullscreen rule");
    if (!s.group.empty())
        return std::unexpected("group rule");
    if (!s.monitor.empty() && s.monitor != "unset")
        return std::unexpected("monitor rule");
    if (!s.workspace.empty() && s.workspace != "unset") {
        const auto NAME   = s.workspace.substr(0, s.workspace.find(' '));
        const auto TARGET = State::Workspace::resolver()->getWorkspaceTargetFromString(NAME, ws->m_monitor.lock());
        if (!walk.focused || !TARGET.valid() || State::Workspace::state()->find(TARGET) != ws)
            return std::unexpected("workspace rule");
    }
    if (!s.floating.value_or(false)) {
        if (s.pseudo.value_or(false))
            return std::unexpected("pseudo rule");
        return SPlacement{};
    }
    if (!walk.unsureShape.empty())
        return std::unexpected(walk.unsureShape);
    if (!walk.focused)
        return std::unexpected("floats, but not on the focused workspace");
    if (s.reshaped)
        return std::unexpected("floats with a border, decorate or size limit rule");
    if (!s.size)
        return std::unexpected("floats without a size rule");
    if (!s.position && !s.center.value_or(false))
        return std::unexpected("floats without center or move");
    return SPlacement{.floating = true, .size = *s.size, .position = s.position};
}

std::optional<Vector2D> evaluate(const Math::SExpressionVec2& expr, const PHLMONITOR& mon, std::optional<Vector2D> windowSize) {
    std::optional<Vector2D> first;
    for (const double SEED : {0.0, 1.0}) {
        const auto AT = [&](const std::string& text) {
            Math::CExpression e;
            e.addVariable("window_w", windowSize ? windowSize->x : 640 + 977 * SEED);
            e.addVariable("window_h", windowSize ? windowSize->y : 400 + 613 * SEED);
            e.addVariable("window_x", 37 + 1153 * SEED);
            e.addVariable("window_y", 23 + 719 * SEED);
            e.addVariable("monitor_w", mon->m_size.x);
            e.addVariable("monitor_h", mon->m_size.y);
            e.addVariable("cursor_x", 101 + 887 * SEED);
            e.addVariable("cursor_y", 59 + 431 * SEED);
            return e.compute(text);
        };
        const auto X = AT(expr.x);
        const auto Y = AT(expr.y);
        if (!X || !Y || !std::isfinite(*X) || !std::isfinite(*Y))
            return std::nullopt;
        const Vector2D V{*X, *Y};
        if (first && *first != V)
            return std::nullopt;
        first = V;
    }
    return first;
}

std::expected<CBox, std::string> floatingBox(const SPlacement& plan, const PHLWORKSPACE& ws) {
    static auto PONSCREEN = CConfigValue<Config::INTEGER>("misc:new_float_force_onscreen");
    static auto PGRAB     = CConfigValue<Config::INTEGER>("general:extend_border_grab_area");
    const auto  MON       = ws ? ws->m_monitor.lock() : nullptr;
    const auto  SPACE     = ws ? ws->space() : nullptr;
    if (!MON || !SPACE)
        return std::unexpected("no monitor");
    const auto SIZE = evaluate(plan.size, MON, std::nullopt);
    if (!SIZE || SIZE->x < 1 || SIZE->y < 1)
        return std::unexpected("size rule depends on the window or cursor");
    const auto& AREA = SPACE->workArea(true);
    CBox        box{AREA.middle() - *SIZE / 2.F, *SIZE};
    if (plan.position) {
        const auto POS = evaluate(*plan.position, MON, *SIZE);
        if (!POS)
            return std::unexpected("move rule depends on the window or cursor");
        box.x = POS->x + MON->logicalBox().x;
        box.y = POS->y + MON->logicalBox().y;
    }
    const CBox OUTER = box.copy().expand(2.0 * borderSize() + std::max<Config::INTEGER>(0, *PGRAB));
    if (*PONSCREEN == 2 && (OUTER.x < AREA.x || OUTER.y < AREA.y || OUTER.x + OUTER.w > AREA.x + AREA.w || OUTER.y + OUTER.h > AREA.y + AREA.h))
        return std::unexpected("too close to the screen edge");
    if (*PONSCREEN == 1 && box.intersection(AREA).empty())
        return std::unexpected("off screen");
    return box.round().expand(borderSize());
}

struct SPlace {
    PHLWORKSPACE ws;
    SPlacement   plan;
    CBox         floatBox;
};

std::expected<SPlace, std::string> placeFor(const SLaunch& launch) {
    const auto WS = workspaceNamed(launch.workspace);
    if (!WS || !WS->m_monitor)
        return std::unexpected("no such workspace");
    if (!isDwindle(WS->space()))
        return std::unexpected("layout is not dwindle");
    if (Fullscreen::controller()->hasFullscreen(WS, std::nullopt))
        return std::unexpected("workspace has a fullscreen window");
    SPlace place{.ws = WS, .plan = {}, .floatBox = {}};
    if (!launch.appClass.empty()) {
        const auto FOUND = placementFor(launch.appClass, WS);
        if (!FOUND)
            return std::unexpected(FOUND.error());
        place.plan = *FOUND;
    }
    if (place.plan.floating) {
        const auto BOX = floatingBox(place.plan, WS);
        if (!BOX)
            return std::unexpected(BOX.error());
        place.floatBox = *BOX;
    }
    return place;
}

void show(const std::string& token, const SPlace& place, bool delayed) {
    auto* r = find(token);
    if (!r)
        return;
    const auto& WS     = place.ws;
    const auto  LAUNCH = r->launch;
    auto        card   = makeShared<SCard>();
    card->token        = token;
    card->workspace    = WS;
    card->mars         = LAUNCH.mars;
    card->iconScale    = WS->m_monitor->m_scale;
    card->iconPixels   = rasterIcon(LAUNCH.icon, card->iconScale);
    card->letter       = card->iconPixels ? "" : firstLetter(LAUNCH.name);
    if (!card->mars && !LAUNCH.caption.empty()) {
        card->caption   = LAUNCH.caption;
        card->captionAt = Time::steadyNow();
    }
    Animation::mgr()->createAnimation(0.F, card->focus, Config::animationTree()->getAnimationPropertyConfig("border"), AVARDAMAGE_NONE);
    g_cards.push_back(card);

    const auto FOCUSED      = Desktop::focusState()->window();
    const bool FOCUS_STAYED = !delayed || !FOCUSED || FOCUSED == r->focusedAtReserve.lock();
    r->held                 = false;
    r->card                 = card;
    r->focusedAtReserve.reset();
    if (place.plan.floating) {
        card->floating = true;
        card->box      = place.floatBox;
        r->floating    = place.plan;
        r->floatArea   = WS->space()->workArea(true);
        setHooks(true, true);
        post(std::format("reserved,{},{},floating", token, boxText(place.floatBox)));
    } else {
        auto target = CPlaceholder::create(token, card);
        r->target   = target;
        r->floating.reset();
        setHooks(true, true);
        g_layoutManager->newTarget(target, WS->space());
    }
    card->bornAt = Time::steadyNow();
    if (WS == predictedWorkspace() && FOCUS_STAYED)
        holdFocus(card);
    ensureStageListener();
}

void appear(const std::string& token) {
    auto* r = find(token);
    if (!r || !r->held)
        return;
    stopShowTimer(*r);
    if (const auto PLACE = placeFor(r->launch))
        show(token, *PLACE, true);
}

int luaReserve(lua_State* L) {
    const auto TOKEN = stringArg(L, 1);
    if (TOKEN.empty())
        return fail(L, "token required");
    if (find(TOKEN))
        return fail(L, "token in use");
    double delayMs = 0;
    if (lua_gettop(L) >= 8 && !lua_isnil(L, 8)) {
        if (!lua_isnumber(L, 8))
            return fail(L, "show_after_ms must be a number");
        delayMs = lua_tonumber(L, 8);
        if (!std::isfinite(delayMs) || delayMs < 0)
            return fail(L, "show_after_ms must be 0 or more");
    }
    SLaunch launch{.workspace = stringArg(L, 2),
                   .icon      = stringArg(L, 3),
                   .name      = stringArg(L, 4),
                   .appClass  = stringArg(L, 6),
                   .scope     = stringArg(L, 7),
                   .caption   = "",
                   .mars      = lua_gettop(L) >= 5 && lua_toboolean(L, 5)};
    const auto PLACE = placeFor(launch);
    if (!PLACE)
        return fail(L, PLACE.error());

    auto& r  = g_reservations.emplace_back();
    r.token  = TOKEN;
    r.launch = std::move(launch);
    if (delayMs <= 0) {
        show(TOKEN, *PLACE, false);
        return ok(L);
    }
    r.held             = true;
    r.focusedAtReserve = Desktop::focusState()->window();
    if (PLACE->plan.floating)
        r.floating = PLACE->plan;
    r.showTimer = makeShared<CEventLoopTimer>(std::chrono::duration_cast<Time::steady_dur>(std::chrono::duration<double, std::milli>(delayMs)),
                                              [TOKEN](SP<CEventLoopTimer>, void*) { appear(TOKEN); }, nullptr);
    g_pEventLoopManager->addTimer(r.showTimer);
    return ok(L);
}

int luaClaimNext(lua_State* L) {
    const auto TOKEN = stringArg(L, 1);
    const auto R     = find(TOKEN);
    if (!R)
        return fail(L, "no such reservation");
    if (lua_gettop(L) < 2 || !lua_tolstring(L, 2, nullptr))
        return fail(L, "class regex required");
    try {
        R->claim = std::regex(lua_tolstring(L, 2, nullptr));
    } catch (const std::regex_error& e) { return fail(L, std::string{"bad regex: "} + e.what()); }
    return ok(L);
}

int luaSetCaption(lua_State* L) {
    if (auto* r = find(stringArg(L, 1)); r && r->held) {
        r->launch.caption = stringArg(L, 2);
        return ok(L);
    }
    const auto CARD = cardFor(stringArg(L, 1));
    if (!CARD)
        return fail(L, "no such reservation");
    if (CARD->mars)
        return ok(L);
    CARD->caption = stringArg(L, 2);
    CARD->captionTex.reset();
    CARD->captionAt = Time::steadyNow();
    ensureStageListener();
    return ok(L);
}

int luaRelease(lua_State* L) {
    const auto TOKEN = stringArg(L, 1);
    if (!find(TOKEN))
        return fail(L, "no such reservation");
    drop(TOKEN, true);
    return ok(L);
}

int luaList(lua_State* L) {
    std::string out;
    for (const auto& r : g_reservations) {
        const auto WS = r.workspace();
        out += std::format("{} {} {} {}\n", r.token, WS ? WS->addressableName() : "-", boxText(r.target ? r.target->position() : r.box()),
                           r.held ? "held" : r.target ? "tiled" : "floating");
    }
    for (const auto& c : g_cards)
        out += std::format("card {} {}{}\n", c->token, boxText(c->box), c->claimed ? " handoff" : c->leaveAt ? " leaving" : "");
    lua_pushstring(L, out.c_str());
    return 1;
}

bool wouldAutoGroup(const PHLWINDOW& w) {
    const auto FOCUSED = Desktop::focusState()->window();
    return FOCUSED && FOCUSED->grouping().group() && FOCUSED->m_workspace == w->m_workspace;
}

UP<SEventLoopDoLaterLock> g_landingCheck;

void checkLandings() {
    for (const auto& c : g_cards) {
        if (!c->landing)
            continue;
        c->landing   = false;
        const auto W = c->handoff.lock();
        if (!W || !W->mapped())
            continue;
        const auto GOT = W->geometricBox(Desktop::View::IGeometric::GEOMETRIC_GOAL).expand(borderSize());
        if (std::abs(GOT.x - c->box.x) < 1 && std::abs(GOT.y - c->box.y) < 1 && std::abs(GOT.w - c->box.w) < 1 && std::abs(GOT.h - c->box.h) < 1)
            continue;
        post(std::format("mismatch,{},{},{}", c->token, boxText(c->box), boxText(GOT)));
        damageCard(*c);
        c->box = GOT;
        damageCard(*c);
    }
}

void openedElsewhere(const std::string& token, const PHLWINDOW& w) {
    post(std::format("claimed,{},{:x}", token, rc<uintptr_t>(w.get())));
    if (const auto* r = find(token))
        letFocusGo(r->card.lock(), false);
    drop(token, true);
}

void onOpenEarly(PHLWINDOW w) {
    if (!w || g_reservations.empty())
        return;
    const auto WT = w->windowTarget();
    if (!WT)
        return;
    SNewWindow  facts{.appClass = w->metadata().appID(), .pid = w->backend().pid(), .cgroup = std::nullopt};
    std::string elsewhere;
    for (auto& r : g_reservations) {
        if (r.floating.has_value() != WT->floating() || !launchedBy(r, facts))
            continue;
        if (r.held || (r.target && !r.target->space()) || r.workspace() != w->m_workspace || WT->space() || wouldAutoGroup(w)) {
            if (elsewhere.empty())
                elsewhere = r.token;
            continue;
        }
        const auto TARGET = r.target;
        const auto TOKEN  = r.token;
        const auto CARD   = r.card.lock();
        std::erase_if(g_reservations, [&](const auto& x) { return x.token == TOKEN; });
        if (TARGET)
            TARGET->swap(WT);
        w->m_ruleApplicator->animationStyle().set("popin 100%", Desktop::Types::PRIORITY_SET_PROP);
        if (CARD) {
            if (g_hold.card.lock() == CARD)
                stopHold();
            g_snapping = w;
            setHook(g_setGradientHook, true);
            g_snapTidy = g_pEventLoopManager->doLaterLock([] {
                setHook(g_setGradientHook, false);
                g_snapping.reset();
            });
            CARD->claimed = true;
            CARD->handoff = w;
            if (CARD->floating) {
                CARD->landing  = true;
                g_landingCheck = g_pEventLoopManager->doLaterLock([] { checkLandings(); });
            }
            setHook(g_borderDrawHook, true);
            ensureStageListener();
        }
        post(std::format("claimed,{},{:x}", TOKEN, rc<uintptr_t>(w.get())));
        setHooks(!g_cards.empty(), placedAny());
        return;
    }
    if (!elsewhere.empty())
        openedElsewhere(elsewhere, w);
}

void refreshFloating() {
    bool lost = false;
    for (auto& r : g_reservations) {
        const auto WS   = r.workspace();
        const auto CARD = r.card.lock();
        if (!r.floating || r.lost || !WS || !WS->space() || !CARD)
            continue;
        const auto AREA = WS->space()->workArea(true);
        if (AREA == r.floatArea)
            continue;
        r.floatArea    = AREA;
        const auto BOX = floatingBox(*r.floating, WS);
        if (!BOX) {
            r.lost = lost = true;
            continue;
        }
        if (*BOX == CARD->box)
            continue;
        damageCard(*CARD);
        CARD->box = *BOX;
        damageCard(*CARD);
        post(std::format("moved,{},{},floating", r.token, boxText(*BOX)));
    }
    if (lost)
        g_lostTidy = g_pEventLoopManager->doLaterLock([] {
            std::vector<std::string> gone;
            for (const auto& r : g_reservations)
                if (r.lost)
                    gone.push_back(r.token);
            for (const auto& t : gone)
                drop(t, true);
        });
}

void onWorkspaceRemoved() {
    std::vector<std::string> gone;
    for (const auto& r : g_reservations)
        if (!r.held && !r.workspace())
            gone.push_back(r.token);
    for (const auto& t : gone)
        drop(t, false);
    std::erase_if(g_cards, [](const SP<SCard>& c) {
        if (c->workspace.lock())
            return false;
        liftOpenStyle(*c);
        return true;
    });
    setHooks(!g_cards.empty(), placedAny());
}

void registerConfig() {
    using namespace Config::Values;
    cfg.bg            = makeShared<CColorValue>("plugin:mars_hyprskeleton:bg", "glass tint, the scheme's background", 0xFF2D353B);
    cfg.fg            = makeShared<CColorValue>("plugin:mars_hyprskeleton:fg", "letter and caption, the scheme's foreground", 0xFFD3C6AA);
    cfg.glassAlpha    = makeShared<CFloatValue>("plugin:mars_hyprskeleton:glass_alpha", "tint alpha over the blur", 0.85F, SFloatValueOptions{.min = 0.F, .max = 1.F});
    cfg.font          = makeShared<CStringValue>("plugin:mars_hyprskeleton:font", "caption and letter font", "system-ui");
    for (const auto& v : std::initializer_list<SP<IValue>>{cfg.bg, cfg.fg, cfg.glassAlpha, cfg.font})
        HyprlandAPI::addConfigValueV2(PHANDLE, v);
}

CFunctionHook* makeHook(const std::string& name, const std::string& prefix, void* to) {
    auto* hook = HyprlandAPI::createFunctionHook(PHANDLE, findFunction(name, prefix), to);
    if (!hook)
        throw std::runtime_error("[mars-hyprskeleton] could not hook " + name);
    return hook;
}

}

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()}) {
        HyprlandAPI::addNotification(PHANDLE, "[mars-hyprskeleton] built for a different Hyprland, run: make -C ~/stow/src/mars-hyprskeleton install",
                                     CHyprColor{1.0, 0.2, 0.2, 1.0}, 8000);
        throw std::runtime_error("[mars-hyprskeleton] version mismatch");
    }

    registerConfig();

    g_updateTiledAlgoHook = makeHook("updateTiledAlgo", "Layout::CAlgorithm::updateTiledAlgo(", rc<void*>(&onUpdateTiledAlgo));
    g_renderWindowsHook   = makeHook("renderWorkspaceWindows",
                                     "Render::IHyprRenderer::renderWorkspaceWindows(Render::CRenderContext&, Hyprutils::Memory::CSharedPointer<Monitor::CMonitor>, "
                                       "Hyprutils::Memory::CSharedPointer<Workspace::CHLWorkspace>, std::chrono::time_point<std::chrono::_V2::steady_clock, std::chrono::duration<long, "
                                       "std::ratio<1l, 1000000000l> > > const&, Render::eSceneMode)",
                                     rc<void*>(&onRenderWindows));
    g_commitWindowHook    = makeHook("commitWindow", "Desktop::View::CWindow::commitWindow(", rc<void*>(&onCommitWindow));
    g_predictSizeHook     = makeHook("predictSizeForNewTiledTarget", "Layout::CLayoutManager::predictSizeForNewTiledTarget(", rc<void*>(&onPredictSize));
    g_setGradientHook     = makeHook("setTarget", "CAnimatedDecorationGradient::setTarget(", rc<void*>(&onSetGradient));
    g_borderDrawHook      = makeHook("draw", "CHyprBorderDecoration::draw(", rc<void*>(&onBorderDraw));
    g_closeWindowHook     = makeHook("closeWindow", "Config::Actions::closeWindow(", rc<void*>(&onCloseWindow));
    g_renderFadeoutsHook  = makeHook("renderFadeouts",
                                     "Render::IHyprRenderer::renderFadeouts(Render::CRenderContext&, Hyprutils::Memory::CSharedPointer<Monitor::CMonitor>, Desktop::eFadeoutPlane, "
                                      "Hyprutils::Memory::CSharedPointer<Workspace::CHLWorkspace>, Render::eSceneMode)",
                                     rc<void*>(&onRenderFadeouts));
    if (!g_updateTiledAlgoHook->hook())
        throw std::runtime_error("[mars-hyprskeleton] could not hook updateTiledAlgo");

    HyprlandAPI::addLuaFunction(PHANDLE, "mars_hyprskeleton", "reserve", luaReserve);
    HyprlandAPI::addLuaFunction(PHANDLE, "mars_hyprskeleton", "claim_next", luaClaimNext);
    HyprlandAPI::addLuaFunction(PHANDLE, "mars_hyprskeleton", "set_caption", luaSetCaption);
    HyprlandAPI::addLuaFunction(PHANDLE, "mars_hyprskeleton", "release", luaRelease);
    HyprlandAPI::addLuaFunction(PHANDLE, "mars_hyprskeleton", "list", luaList);

    g_openEarlyListener        = Event::bus()->m_events.window.openEarly.listen([](PHLWINDOW w) { onOpenEarly(w); });
    g_workspaceRemovedListener = Event::bus()->m_events.workspace.removed.listen([](PHLWORKSPACEREF) { onWorkspaceRemoved(); });

    return {"mars-hyprskeleton", "reserves a layout slot for a window that is about to open", "marsian", "0.2"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    g_openEarlyListener.reset();
    g_workspaceRemovedListener.reset();
    for (auto* hook : {g_updateTiledAlgoHook, g_renderWindowsHook, g_commitWindowHook, g_predictSizeHook, g_setGradientHook, g_borderDrawHook, g_closeWindowHook, g_renderFadeoutsHook})
        if (hook)
            HyprlandAPI::removeFunctionHook(PHANDLE, hook);
    g_updateTiledAlgoHook = g_renderWindowsHook = g_commitWindowHook = g_predictSizeHook = g_setGradientHook = g_borderDrawHook = g_closeWindowHook = g_renderFadeoutsHook =
        nullptr;
    g_hooked.clear();
    std::vector<std::string> tokens;
    for (const auto& r : g_reservations)
        tokens.push_back(r.token);
    for (const auto& t : tokens)
        drop(t, true);
    for (const auto& c : g_cards) {
        damageCard(*c);
        liftOpenStyle(*c);
    }
    stopHold();
    g_cards.clear();
    g_stageListener.reset();
    g_activeListener.reset();
    g_tidy.reset();
    g_holdTidy.reset();
    g_snapTidy.reset();
    g_lostTidy.reset();
    g_landingCheck.reset();
    for (const auto* fn : {"reserve", "claim_next", "set_caption", "release", "list"})
        HyprlandAPI::removeLuaFunction(PHANDLE, "mars_hyprskeleton", fn);
}
