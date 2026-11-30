#pragma once
// Window rules read ahead: whether a launch can be placed, and where a floating window will land.
#include "common.hpp"

namespace mars_hyprskeleton {

struct SPlacement {
    bool                                 floating = false;
    Math::SExpressionVec2                size;
    std::optional<Math::SExpressionVec2> position;
};

std::expected<SPlacement, std::string> placementFor(const std::string& appClass, const PHLWORKSPACE& ws);
std::expected<CBox, std::string> floatingBox(const SPlacement& plan, const PHLWORKSPACE& ws);

}
