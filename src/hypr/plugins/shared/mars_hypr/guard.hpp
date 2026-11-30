// mars_hypr: an exception in a plugin's callback turns the plugin off instead of taking Hyprland down.
#pragma once

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>

#include <exception>
#include <string>

#pragma GCC visibility push(hidden)

namespace mars_hypr {

    template <typename Fn, typename OnError>
    bool guarded(const char* where, Fn&& fn, OnError&& onError) noexcept {
        try {
            fn();
            return true;
        } catch (const std::exception& e) {
            onError(where, e.what());
        } catch (...) {
            onError(where, "unknown error");
        }
        return false;
    }

    template <typename Stop>
    void turnOffAfterError(HANDLE handle, const char* plugin, bool& broken, const char* where, const char* what, Stop&& stop) noexcept {
        if (broken)
            return;
        broken = true;
        try {
            stop();
        } catch (...) {}
        try {
            HyprlandAPI::addNotification(handle, std::string{"["} + plugin + "] turned off after an error in " + where + ": " + what + ". Reload the plugin to try again.",
                                         CHyprColor{1.0, 0.3, 0.3, 1.0}, 10000);
        } catch (...) {}
    }

}

#pragma GCC visibility pop
