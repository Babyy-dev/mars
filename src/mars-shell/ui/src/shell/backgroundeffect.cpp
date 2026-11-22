#include "backgroundeffect.h"

#include <QGuiApplication>
#include <QQuickWindow>
#include <QtGui/qpa/qplatformwindow_p.h>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <wayland-client.h>

#include "blurarea.h"
#include "qwayland-ext-background-effect-v1.h"

using QWaylandWindowIf = QNativeInterface::Private::QWaylandWindow;

namespace {

class BlurManager : public QWaylandClientExtensionTemplate<BlurManager>,
                    public QtWayland::ext_background_effect_manager_v1
{
public:
    BlurManager() : QWaylandClientExtensionTemplate(1) { initialize(); }
    static BlurManager *get()
    {
        static BlurManager *manager = new BlurManager;
        return manager;
    }
    bool canBlur() const { return isActive() && (m_capabilities & capability_blur); }

protected:
    void ext_background_effect_manager_v1_capabilities(uint32_t flags) override
    {
        m_capabilities = flags;
    }

private:
    uint32_t m_capabilities = 0;
};

wl_compositor *compositor()
{
    auto *app = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>();
    return app ? app->compositor() : nullptr;
}

ext_background_effect_surface_v1 *effectFor(QWindow *window)
{
    if (!BlurManager::get()->canBlur())
        return nullptr;
    auto *wayland = window->nativeInterface<QWaylandWindowIf>();
    if (!wayland || !wayland->surface())
        return nullptr;
    return static_cast<ext_background_effect_surface_v1 *>(BlurManager::get()->get_background_effect(
        static_cast<wl_surface *>(wayland->surface())));
}

}

BackgroundEffect::BackgroundEffect(QQuickWindow *window) : m_window(window)
{
    if (auto *wayland = window->nativeInterface<QWaylandWindowIf>()) {
        connect(wayland, &QWaylandWindowIf::surfaceCreated, this,
                &BackgroundEffect::surfaceCreated);
        connect(wayland, &QWaylandWindowIf::surfaceDestroyed, this, &BackgroundEffect::release);
    }
    connect(window, &QQuickWindow::afterAnimating, this, &BackgroundEffect::collect);
    surfaceCreated();
}

BackgroundEffect::~BackgroundEffect()
{
    release();
}

void BackgroundEffect::release()
{
    if (m_effect)
        ext_background_effect_surface_v1_destroy(std::exchange(m_effect, nullptr));
    m_hasSent = false;
}

void BackgroundEffect::surfaceCreated()
{
    m_hasSent = false;
    m_effect = effectFor(m_window);
}

void BackgroundEffect::collect()
{
    const QList<BlurArea *> areas = BlurArea::in(m_window);
    if (!m_effect && BlurManager::get()->canBlur() && !areas.isEmpty())
        surfaceCreated();
    if (!m_effect)
        return;
    QRegion region;
    for (BlurArea *area : areas)
        area->addTo(region);
    send(region);
}

void BackgroundEffect::send(const QRegion &region)
{
    if (m_hasSent && region == m_sent)
        return;
    wl_compositor *wlCompositor = compositor();
    if (!wlCompositor)
        return;
    m_sent = region;
    m_hasSent = true;
    if (region.isEmpty()) {
        ext_background_effect_surface_v1_set_blur_region(m_effect, nullptr);
        return;
    }
    wl_region *wlRegion = wl_compositor_create_region(wlCompositor);
    for (const QRect &rect : region)
        wl_region_add(wlRegion, rect.x(), rect.y(), rect.width(), rect.height());
    ext_background_effect_surface_v1_set_blur_region(m_effect, wlRegion);
    wl_region_destroy(wlRegion);
}
