// mars_hypr: Hyprland's animated variables on a spring: registering its curve, a config that uses it, and starting one with a velocity.
#pragma once

#include <hyprland/src/includes.hpp>
#include <hyprland/src/animation/AnimationManager.hpp>
#include <hyprland/src/helpers/memory/Memory.hpp>
#include <hyprutils/animation/AnimatedVariable.hpp>
#include <hyprutils/animation/AnimationConfig.hpp>
#include <hyprutils/animation/AnimationManager.hpp>

#include "reach.hpp"
#include "spring_curve.hpp"

#include <string>

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    using Hyprutils::Animation::CBaseAnimatedVariable;
    using Hyprutils::Animation::SAnimationPropertyConfig;

    inline void registerSpring(const std::string& name, const SSpring& spring, double span) {
        Animation::mgr()->addSpringWithName(name, springCurve(spring, span));
    }

    inline SP<SAnimationPropertyConfig> springConfig(const SP<SAnimationPropertyConfig>& values, const std::string& curve) {
        auto config              = makeShared<SAnimationPropertyConfig>(*values);
        config->overridden       = true;
        config->internalBezier   = curve;
        config->pValues          = config;
        config->pParentAnimation = {};
        return config;
    }

    using SSpringVelocity = SPrivate<struct SpringVelocity, float CBaseAnimatedVariable::*>;
    template struct SReach<SSpringVelocity, &CBaseAnimatedVariable::m_fSpringVelocity>;

    template <typename Var, typename Value>
    void startSpring(Var& var, const Value& from, const Value& goal, const SP<SAnimationPropertyConfig>& config, float velocity) {
        var.setCallbackOnEnd(nullptr);
        var.setValueAndWarp(from);
        var.setConfig(config);
        var = goal;
        var.*reach(SSpringVelocity{}) = velocity;
    }

}

#pragma GCC visibility pop
