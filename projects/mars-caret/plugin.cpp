// mars-caret.so: `hyprctl marscaret` -> where the focused text field's caret is, in
// global logical px. Read-only: it hooks nothing and changes nothing.
//
//   {"active": true, "x": 6620, "y": 4010, "w": 2, "h": 20}   caret known
//   {"active": true, "why": "no caret sent", ...}             text field focused, but no caret: "why" says why
//   {"active": false}                                         no text field focused
//
// Apps report the caret to the compositor over text-input (v3, or v1 for Chromium), but Hyprland only
// collects it while an input method is registered; the mars-caret program
// (main.c) registers a do-nothing one for that. mars-emoji reads this to open
// next to the caret, like Windows' Win+. panel.

#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/managers/input/InputManager.hpp>
#include <hyprland/src/managers/input/TextInput.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>

#include <format>
#include <stdexcept>

// Hyprland 0.57 moved hyprctl commands to IPC::Socket1 (SCommand/SRequest/SResponse).
// Build against either, so a machine a version ahead or behind still gets the plugin.
#if __has_include(<hyprland/src/ipc/s1/S1.hpp>)
#define MARS_IPC_S1 1
#endif

namespace {
    HANDLE PHANDLE = nullptr;
#ifdef MARS_IPC_S1
    SP<IPC::Socket1::SCommand> command;
#else
    SP<SHyprCtlCommand> command;
#endif

    std::string caret() {
        if (!g_pInputManager)
            return R"({"active": false})";
        CTextInput* ti = g_pInputManager->m_relay.getFocusedTextInput();
        if (!ti || !ti->isEnabled())
            return R"({"active": false})";
        const auto resource = ti->focusedSurface();
        if (!resource)
            return R"({"active": true, "why": "no surface"})";
        // Every refocus (e.g. mars-emoji closing) resets hasCursorRectangle(). GTK resends
        // the caret straight away, Chromium/Electron only once it moves, so until then use
        // the last one sent, which Hyprland keeps: the caret rarely moves while unfocused.
        const CBox c = ti->cursorBox();  // surface-local
        if (!ti->hasCursorRectangle() && c.w == 0 && c.h == 0 && c.x == 0 && c.y == 0)
            return std::format(R"({{"active": true, "why": "no caret sent", "v3": {}}})", ti->isV3());
        const auto surface = Desktop::View::CWLSurface::fromResource(resource);
        if (!surface)
            return std::format(R"({{"active": true, "why": "unknown surface", "cx": {}, "cy": {}}})", c.x, c.y);
        const auto box = surface->getSurfaceBoxGlobal();
        if (!box)
            return std::format(R"({{"active": true, "why": "surface not placed", "cx": {}, "cy": {}}})", c.x, c.y);
        return std::format(R"({{"active": true, "x": {}, "y": {}, "w": {}, "h": {}}})", (int)(box->x + c.x), (int)(box->y + c.y),
                           (int)c.w, (int)c.h);
    }
} // namespace

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;
    if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()}) {
        HyprlandAPI::addNotification(PHANDLE, "[mars-caret] built for a different Hyprland, run: make -C ~/stow/projects/mars-caret install",
                                     CHyprColor{1.0, 0.2, 0.2, 1.0}, 8000);
        throw std::runtime_error("[mars-caret] version mismatch");
    }
#ifdef MARS_IPC_S1
    command = HyprlandAPI::registerHyprCtlCommand(
        PHANDLE, IPC::Socket1::SCommand{.name    = "marscaret",
                                        .match   = IPC::Socket1::COMMAND_MATCH_EXACT,
                                        .handler = [](const IPC::Socket1::SRequest&) -> IPC::Socket1::SResponse { return caret(); }});
#else
    command = HyprlandAPI::registerHyprCtlCommand(
        PHANDLE, SHyprCtlCommand{.name = "marscaret", .exact = true, .fn = [](eHyprCtlOutputFormat, std::string) { return caret(); }});
#endif
    return {"mars-caret", "hyprctl marscaret: where the text caret is (for mars-emoji)", "marsian", "0.1"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    if (command)
        HyprlandAPI::unregisterHyprCtlCommand(PHANDLE, command);
}
