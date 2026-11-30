// mars_hypr: a spring's hyprutils curve, also for stepping a value per frame with advanceSpring.
#pragma once

#include <hyprutils/animation/AnimationManager.hpp>

#include "spring_shape.hpp"

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    inline Hyprutils::Animation::SSpringCurve springCurve(const SSpring& spring, double span) {
        const double SPAN = std::max(span, 1.0);
        return {
            .stiffness       = static_cast<float>(spring.w0 * spring.w0),
            .damping         = static_cast<float>(2.0 * spring.zeta * spring.w0),
            .mass            = 1.F,
            .valueEpsilon    = static_cast<float>(0.25 / SPAN),
            .velocityEpsilon = static_cast<float>(2.0 / SPAN),
        };
    }

}

#pragma GCC visibility pop
