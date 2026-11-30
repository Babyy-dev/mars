// mars-fling2snap: the glide, a window's on-screen position travelling to its rest on a spring, catching or releasing it, and a parked window's position following its size.
#include "spring.hpp"
#include "mars_hypr/spring.hpp"

#include <array>

namespace mars_fling2snap {
    using Hyprutils::Animation::CBaseAnimatedVariable;
    using SEndCallback = mars_hypr::SPrivate<struct EndCallback, CBaseAnimatedVariable::CallbackFun CBaseAnimatedVariable::*>;
}

template struct mars_hypr::SReach<mars_fling2snap::SEndCallback, &Hyprutils::Animation::CBaseAnimatedVariable::m_fEndCallback>;

namespace mars_fling2snap {

    namespace {

        using Desktop::Types::PRIORITY_SET_PROP;
        using Hyprutils::Animation::SAnimationPropertyConfig;

        constexpr const char*                SPRING_NAME  = "mars_fling2snap";
        constexpr const char*                SPRING_CURVE = "spring:mars_fling2snap";
        constexpr const char*                MOVE_CONFIG  = "windowsMove";
        constexpr const char*                OPEN_CONFIG  = "windowsIn";
        constexpr double                     MIN_GLIDE_PX = 0.5;
        constexpr std::array<const char*, 4> TREE_CONFIGS = {"windowsMove", "windowsIn", "windowsOut", "windows"};

        struct SGlideEnded {
            void operator()(WP<CBaseAnimatedVariable> var) const;
        };

        struct SGlide {
            PHLWINDOWREF                 window;
            WP<CBaseAnimatedVariable>    var;
            SP<SAnimationPropertyConfig> config;
            std::string                  restoreTo;
            double                       length = 1;
            bool                         movesDespiteNoAnim = false;
            std::optional<bool>          ownNoAnim;
        };

        std::vector<SGlide> g_glides;

        SGlide* glideOf(const PHLWINDOW& w) {
            std::erase_if(g_glides, [](const SGlide& g) { return g.var.expired() || g.window.expired(); });
            const auto IT = std::ranges::find_if(g_glides, [&w](const SGlide& g) { return g.window.lock() == w; });
            return IT == g_glides.end() ? nullptr : &*IT;
        }

        SGlide& glideEntry(const PHLWINDOW& w) {
            if (auto* g = glideOf(w))
                return *g;
            auto& g  = g_glides.emplace_back();
            g.window = w;
            return g;
        }

        bool endsWithUs(CBaseAnimatedVariable* var) {
            return (var->*reach(SEndCallback{})).target<SGlideEnded>() != nullptr;
        }

        bool running(const SGlide& g) {
            return !g.var.expired() && g.var->isBeingAnimated() && g.var->getConfig().lock() == g.config;
        }

        std::string treeName(const SP<SAnimationPropertyConfig>& config) {
            for (const char* name : TREE_CONFIGS) {
                if (config && Config::animationTree()->getAnimationPropertyConfig(name) == config)
                    return name;
            }
            return {};
        }

        std::string restoreNameFor(const PHLWINDOW& w, const SP<SAnimationPropertyConfig>& current) {
            if (const auto* G = glideOf(w); G && G->config && G->config == current)
                return G->restoreTo;
            return treeName(current);
        }

        SP<SAnimationPropertyConfig> treeConfig(const std::string& name) {
            const auto CONFIG = name.empty() ? nullptr : Config::animationTree()->getAnimationPropertyConfig(name);
            return CONFIG ? CONFIG : Config::animationTree()->getAnimationPropertyConfig(MOVE_CONFIG);
        }

        void restoreConfig(SGlide& g) {
            if (g.var.expired() || g.var->getConfig().lock() != g.config)
                return;
            if (const auto W = g.window.lock(); W && g.restoreTo == OPEN_CONFIG) {
                W->presentation().setAnimationsToMove();
                return;
            }
            g.var->setConfig(treeConfig(g.restoreTo));
        }

        void moveDespiteNoAnim(SGlide& g, const PHLWINDOW& w) {
            if (g.movesDespiteNoAnim || !w->m_ruleApplicator)
                return;
            auto& noAnim = w->m_ruleApplicator->noAnim();
            if (!noAnim.valueOrDefault())
                return;
            g.ownNoAnim = noAnim.hasValue() && noAnim.getPriority() == PRIORITY_SET_PROP ? std::optional{noAnim.value()} : std::nullopt;
            noAnim.set(false, PRIORITY_SET_PROP);
            g.movesDespiteNoAnim = true;
        }

        void restoreNoAnim(SGlide& g) {
            if (!g.movesDespiteNoAnim)
                return;
            g.movesDespiteNoAnim = false;
            const auto W = g.window.lock();
            if (!W || !W->m_ruleApplicator)
                return;
            auto& noAnim = W->m_ruleApplicator->noAnim();
            if (!noAnim.hasValue() || noAnim.getPriority() != PRIORITY_SET_PROP || noAnim.value())
                return;
            if (g.ownNoAnim)
                noAnim.set(*g.ownNoAnim, PRIORITY_SET_PROP);
            else
                noAnim.unset(PRIORITY_SET_PROP);
        }

        void release(SGlide& g) {
            restoreNoAnim(g);
            if (g.var.expired())
                return;
            if (endsWithUs(g.var.get()))
                g.var->setCallbackOnEnd(nullptr);
            restoreConfig(g);
        }

        void SGlideEnded::operator()(WP<CBaseAnimatedVariable> var) const {
            if (g_broken)
                return;
            guarded("glide end", [&var] {
                std::erase_if(g_glides, [&var](SGlide& g) {
                    if (g.var.expired())
                        return true;
                    if (g.var.get() != var.get())
                        return false;
                    restoreNoAnim(g);
                    restoreConfig(g);
                    return true;
                });
            });
        }

        double longestGlide(double length) {
            double span = length;
            for (const auto& g : g_glides) {
                if (running(g))
                    span = std::max(span, g.length);
            }
            return span;
        }

        void startGlide(const PHLWINDOW& w, const Vector2D& from, const Vector2D& goal, double towardPx, const std::string& restoreTo,
                        const SP<SAnimationPropertyConfig>& values) {
            auto&        var    = w->positionAnimation();
            const double LENGTH = std::hypot(goal.x - from.x, goal.y - from.y);
            const auto   SPRING = throwSpring();
            const double SPEED  = mars_hypr::capSpeed(LENGTH, towardPx, cfg.overshoot->value(), SPRING);
            const auto   CONFIG = mars_hypr::springConfig(values, SPRING_CURVE);

            mars_hypr::registerSpring(SPRING_NAME, SPRING, longestGlide(LENGTH));
            mars_hypr::startSpring(*var, from, goal, CONFIG, sc<float>(SPEED / LENGTH));

            auto& entry     = glideEntry(w);
            entry.var       = var;
            entry.config    = CONFIG;
            entry.restoreTo = restoreTo;
            entry.length    = LENGTH;
            moveDespiteNoAnim(entry, w);
            var->setCallbackOnEnd(SGlideEnded{});
        }

        bool gliding(const PHLWINDOW& w) {
            const auto* G = w ? glideOf(w) : nullptr;
            return G && running(*G);
        }

        void land(const PHLWINDOW& w) {
            forgetGlide(w);
            w->positionAnimation()->warp();
        }

        void moveWithSize(const PHLWINDOW& w, const Vector2D& from) {
            auto&      position = w->positionAnimation();
            auto&      size     = w->sizeAnimation();
            const auto CONFIG   = size->getConfig().lock();
            if (!size->isBeingAnimated() || !position->isBeingAnimated() || !CONFIG || position->getConfig().lock() != CONFIG || treeName(CONFIG).empty())
                return;
            position->setValue(from);
            position->onAnimationBegin();
            size->onAnimationBegin();
        }

    }

    std::optional<Vector2D> glide(const PHLWINDOW& w, const Vector2D& rest, const Vector2D& velocity) {
        if (!w || !w->positionAnimation())
            return std::nullopt;
        const auto TARGET = w->layoutTarget();
        if (!TARGET || !TARGET->space() || !TARGET->floating())
            return std::nullopt;

        auto&          var  = w->positionAnimation();
        const Vector2D FROM = var->value();
        g_layoutManager->setTargetGeom(CBox{rest, TARGET->position().size()}, TARGET);

        const Vector2D GOAL    = TARGET->position().pos();
        const auto     CURRENT = var->getConfig().lock();
        const auto     RESTORE = restoreNameFor(w, CURRENT);
        const auto     VALUES  = CURRENT ? CURRENT->pValues.lock() : nullptr;
        const Vector2D PATH    = GOAL - FROM;
        const double   LENGTH  = std::hypot(PATH.x, PATH.y);
        if (RESTORE.empty()) {
            forgetGlide(w);
            return GOAL;
        }
        if (!VALUES || VALUES->internalEnabled == 0) {
            forgetGlide(w);
            TARGET->warpPositionSize();
            return GOAL;
        }
        if (LENGTH < MIN_GLIDE_PX) {
            land(w);
            return GOAL;
        }

        startGlide(w, FROM, GOAL, (velocity.x * PATH.x + velocity.y * PATH.y) / LENGTH, RESTORE, VALUES);
        return GOAL;
    }

    std::optional<Vector2D> followSize(const PHLWINDOW& w, const Vector2D& from, const Vector2D& rest) {
        if (!w || !w->positionAnimation() || !w->sizeAnimation())
            return std::nullopt;
        const auto TARGET = w->layoutTarget();
        if (!TARGET || !TARGET->space() || !TARGET->floating())
            return std::nullopt;

        const bool GLIDING = gliding(w);
        if (GLIDING)
            forgetGlide(w);
        g_layoutManager->setTargetGeom(CBox{rest, TARGET->position().size()}, TARGET);
        if (!GLIDING)
            moveWithSize(w, from);
        return TARGET->position().pos();
    }

    void forgetGlide(const PHLWINDOW& w) {
        auto* g = w ? glideOf(w) : nullptr;
        if (!g)
            return;
        release(*g);
        std::erase_if(g_glides, [g](const SGlide& other) { return &other == g; });
    }

    void catchGlide(const PHLWINDOW& w) {
        const bool MOVING = gliding(w);
        forgetGlide(w);
        if (!MOVING)
            return;
        const auto TARGET = w->layoutTarget();
        if (!TARGET || !TARGET->space() || !TARGET->floating())
            return;
        g_layoutManager->setTargetGeom(CBox{w->positionAnimation()->value(), TARGET->position().size()}, TARGET);
        w->positionAnimation()->warp();
    }

    void releaseGlides() {
        for (auto& g : g_glides) {
            release(g);
        }
        g_glides.clear();
    }

}
