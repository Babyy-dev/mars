#include <hyprland/src/includes.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/protocols/core/DataDevice.hpp>
#include <hyprland/src/ipc/s2/S2.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/managers/input/InputManager.hpp>

#include <chrono>
#include <cmath>
#include <stdexcept>
#include <string>

namespace {

HANDLE PHANDLE = nullptr;

using InitiateDrag = void (*)(CWLDataDeviceProtocol*, WP<CWLDataSourceResource>, SP<CWLSurfaceResource>, SP<CWLSurfaceResource>);
using EndDrag      = void (*)(CWLDataDeviceProtocol*);

CFunctionHook* g_initiate = nullptr;
CFunctionHook* g_drop     = nullptr;
CFunctionHook* g_abort    = nullptr;
bool           g_dragging = false;

CHyprSignalListener                   g_moveListener;
std::chrono::steady_clock::time_point g_lastMove;
long                                  g_lastX = 0, g_lastY = 0;
bool                                  g_sentMove = false;

void post(std::string data) {
    if (const auto& s = IPC::Socket2::sock())
        s->postEvent({.event = "marsdrag", .data = std::move(data)});
}

std::string mimesOf(const WP<CWLDataSourceResource>& source) {
    std::string out;
    const auto  s = source.lock();
    if (!s)
        return out;
    for (const auto& m : s->mimes()) {
        if (m.empty() || m.find_first_of(",\n") != std::string::npos)
            continue;
        if (!out.empty())
            out += ',';
        out += m;
    }
    return out;
}

void onMove() {
    const auto now = std::chrono::steady_clock::now();
    if (g_sentMove && now - g_lastMove < std::chrono::milliseconds(16))
        return;
    const auto p = g_pInputManager->getMouseCoordsInternal();
    const long x = std::lround(p.x), y = std::lround(p.y);
    if (g_sentMove && x == g_lastX && y == g_lastY)
        return;
    g_lastMove = now;
    g_lastX    = x;
    g_lastY    = y;
    g_sentMove = true;
    post("move," + std::to_string(x) + "," + std::to_string(y));
}

void listenMoves() {
    g_sentMove     = false;
    g_moveListener = Event::bus()->m_events.input.mouse.move.listen([](Vector2D, Event::SCallbackInfo&) { onMove(); });
}

void end(const char* how) {
    if (!g_dragging)
        return;
    g_dragging = false;
    g_moveListener.reset();
    post(std::string{"end,"} + how);
}

void onInitiate(CWLDataDeviceProtocol* self, WP<CWLDataSourceResource> source, SP<CWLSurfaceResource> icon, SP<CWLSurfaceResource> origin) {
    const auto mimes = mimesOf(source);
    reinterpret_cast<InitiateDrag>(g_initiate->m_original)(self, source, icon, origin);
    if (!self->dndActive() || g_dragging)
        return;
    g_dragging = true;
    listenMoves();
    post("start," + mimes);
}

void onDrop(CWLDataDeviceProtocol* self) {
    reinterpret_cast<EndDrag>(g_drop->m_original)(self);
    end("dropped");
}

void onAbort(CWLDataDeviceProtocol* self) {
    reinterpret_cast<EndDrag>(g_abort->m_original)(self);
    end("cancelled");
}

CFunctionHook* hookMember(const std::string& name, void* dest) {
    const std::string wanted = "CWLDataDeviceProtocol::" + name + "(";
    void*             found  = nullptr;
    for (const auto& f : HyprlandAPI::findFunctionsByName(PHANDLE, name)) {
        if (f.demangled.rfind(wanted, 0) != 0)
            continue;
        if (found)
            throw std::runtime_error("[mars-drag] " + name + " is ambiguous");
        found = f.address;
    }
    if (!found)
        throw std::runtime_error("[mars-drag] " + name + " not found");
    return HyprlandAPI::createFunctionHook(PHANDLE, found, dest);
}

}

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    if (std::string{__hyprland_api_get_hash()} != std::string{__hyprland_api_get_client_hash()}) {
        HyprlandAPI::addNotification(PHANDLE, "[mars-drag] built for a different Hyprland, run: make -C ~/stow/src/mars-drag install", CHyprColor{1.0, 0.2, 0.2, 1.0},
                                     8000);
        throw std::runtime_error("[mars-drag] version mismatch");
    }

    g_initiate = hookMember("initiateDrag", reinterpret_cast<void*>(&onInitiate));
    g_drop     = hookMember("dropDrag", reinterpret_cast<void*>(&onDrop));
    g_abort    = hookMember("abortDrag", reinterpret_cast<void*>(&onAbort));

    if (!g_initiate->hook() || !g_drop->hook() || !g_abort->hook()) {
        for (auto* h : {g_initiate, g_drop, g_abort})
            HyprlandAPI::removeFunctionHook(PHANDLE, h);
        throw std::runtime_error("[mars-drag] hooking failed");
    }

    g_dragging = PROTO::data && PROTO::data->dndActive();
    if (g_dragging)
        listenMoves();

    return {"mars-drag", "tells socket2 when a drag and drop starts and ends", "marsian", "0.1"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    end("cancelled");
}
