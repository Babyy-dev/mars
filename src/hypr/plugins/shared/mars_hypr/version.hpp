// mars_hypr: a plugin refuses to load into a Hyprland other than the one it was built for.
#pragma once

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>

#include <stdexcept>
#include <string>

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    inline void requireSameHyprland(const char* plugin) {
        if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()})
            throw std::runtime_error(std::string{"["} + plugin + "] built for a different Hyprland");
    }

}

#pragma GCC visibility pop
