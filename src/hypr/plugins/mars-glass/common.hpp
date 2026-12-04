// mars-glass: includes, the plugin handle and the config values every part reads.
#pragma once

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/plugins/HookSystem.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/desktop/state/FocusState.hpp>
#include <hyprland/src/state/MonitorState.hpp>
#include <hyprland/src/output/Monitor.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/OpenGL.hpp>
#include <hyprland/src/render/Shader.hpp>
#include <hyprland/src/render/Texture.hpp>
#include <hyprland/src/render/Framebuffer.hpp>
#include <hyprland/src/render/Context.hpp>
#include <hyprland/src/helpers/math/Math.hpp>
#include <hyprland/src/config/values/types/BoolValue.hpp>
#include <hyprland/src/config/values/types/IntValue.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <lua.hpp>

#include <algorithm>
#include <cmath>
#include <stdexcept>
#include <string>

namespace mars_glass {

    inline HANDLE PHANDLE = nullptr;

    constexpr const char* PLUGIN = "mars-glass";

    using STextureData = Render::GL::CHyprOpenGLImpl::STextureRenderData;
    using SRectData    = Render::GL::CHyprOpenGLImpl::SRectRenderData;

    // windows, and layer surfaces (the shell's bar and panels)
    enum class eSet : uint8_t {
        WINDOWS,
        PANELS,
    };

    struct SSetConfig {
        SP<Config::Values::CIntValue>  bend;
        SP<Config::Values::CBoolValue> rim;
        SP<Config::Values::CIntValue>  darken;
    };

    struct SConfig {
        SSetConfig windows;
        SSetConfig panels;
        // how much of the bend and rim show on panels, in percent; core works it out from their face
        SP<Config::Values::CIntValue> panelEdge;
    };
    inline SConfig cfg;

} // namespace mars_glass
