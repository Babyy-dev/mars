#include <QtGlobal>
#include <dlfcn.h>
#include <wayland-client-core.h>

extern "C" WL_EXPORT const void *wl_proxy_get_listener(struct wl_proxy *proxy)
{
    using Fn = const void *(*)(struct wl_proxy *);
    static const Fn real = reinterpret_cast<Fn>(dlsym(RTLD_NEXT, "wl_proxy_get_listener"));
    if (!proxy) [[unlikely]] {
        qWarning("wl_proxy_get_listener(nullptr) avoided (QTBUG-145022)");
        return nullptr;
    }
    return real(proxy);
}
