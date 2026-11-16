#include "layersurface.h"

#include <LayerShellQt/Window>
#include <QGuiApplication>
#include <QQuickWindow>
#include <QScreen>
#include <QtGui/qpa/qplatformwindow_p.h>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <wayland-client.h>

#include "blurarea.h"
#include "framepacer.h"
#include "frametiming.h"
#include "qwayland-ext-background-effect-v1.h"
#include "shell.h"
#include "spring.h"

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
    if (!window || !BlurManager::get()->canBlur())
        return nullptr;
    auto *wayland = window->nativeInterface<QWaylandWindowIf>();
    if (!wayland || !wayland->surface())
        return nullptr;
    return static_cast<ext_background_effect_surface_v1 *>(BlurManager::get()->get_background_effect(
        static_cast<wl_surface *>(wayland->surface())));
}

void destroyEffect(ext_background_effect_surface_v1 *effect)
{
    if (effect)
        ext_background_effect_surface_v1_destroy(effect);
}

}

LayerSurface::LayerSurface(QObject *parent)
    : QObject(parent)
    , m_content(new QQuickItem)
{
    m_content->setParent(this);
    Shell::instance()->addSurface(this);
}

LayerSurface::~LayerSurface()
{
    Shell::instance()->removeSurface(this);
    destroyWindow();
    delete m_content;
}

QQmlListProperty<QObject> LayerSurface::data()
{
    return {this, nullptr, &LayerSurface::dataAppend, &LayerSurface::dataCount,
            &LayerSurface::dataAt, &LayerSurface::dataClear};
}

void LayerSurface::dataAppend(QQmlListProperty<QObject> *list, QObject *object)
{
    auto *self = static_cast<LayerSurface *>(list->object);
    self->m_data.append(object);
    if (auto *item = qobject_cast<QQuickItem *>(object))
        item->setParentItem(self->m_content);
    object->setParent(self->m_content);
}

qsizetype LayerSurface::dataCount(QQmlListProperty<QObject> *list)
{
    return static_cast<LayerSurface *>(list->object)->m_data.size();
}

QObject *LayerSurface::dataAt(QQmlListProperty<QObject> *list, qsizetype i)
{
    return static_cast<LayerSurface *>(list->object)->m_data.value(i);
}

void LayerSurface::dataClear(QQmlListProperty<QObject> *list)
{
    static_cast<LayerSurface *>(list->object)->m_data.clear();
}

void LayerSurface::componentComplete()
{
    m_complete = true;
    m_content->setSize(QSizeF(width(), height()));
    sync();
}

template <typename T> void LayerSurface::setConfig(T &member, const T &value)
{
    if (member == value)
        return;
    member = value;
    configure();
    Q_EMIT configChanged();
}

void LayerSurface::setName(const QString &n) { setConfig(m_name, n); }
void LayerSurface::setLayer(Layer l) { setConfig(m_layer, l); }
void LayerSurface::setAnchors(int a) { setConfig(m_anchors, a); }
void LayerSurface::setExclusiveZone(int z) { setConfig(m_zone, z); }
void LayerSurface::setKeyboard(Keyboard k)
{
    if (k == KeyboardNone)
        m_takingKeyboard = false;
    setConfig(m_keyboard, k);
}

void LayerSurface::takeKeyboard()
{
    if (m_takingKeyboard || (m_window && m_window->isActive()))
        return;
    m_takingKeyboard = true;
    configure();
}

void LayerSurface::keyboardArrived()
{
    if (!m_takingKeyboard || !m_window->isActive())
        return;
    m_takingKeyboard = false;
    configure();
}

void LayerSurface::setMargins(const QMargins &margins)
{
    if (margins == m_margins)
        return;
    m_margins = margins;
    configure();
    Q_EMIT marginsChanged();
}

void LayerSurface::setMarginTop(int v)
{
    setMargins({m_margins.left(), v, m_margins.right(), m_margins.bottom()});
}

void LayerSurface::setMarginLeft(int v)
{
    setMargins({v, m_margins.top(), m_margins.right(), m_margins.bottom()});
}

void LayerSurface::setMarginRight(int v)
{
    setMargins({m_margins.left(), m_margins.top(), v, m_margins.bottom()});
}

void LayerSurface::setMarginBottom(int v)
{
    setMargins({m_margins.left(), m_margins.top(), m_margins.right(), v});
}

void LayerSurface::setImplicitWidth(int w)
{
    if (w == m_size.width())
        return;
    m_size.setWidth(w);
    if (m_window)
        m_window->resize(std::max(1, w), m_window->height());
    else
        m_content->setWidth(width());
    Q_EMIT implicitSizeChanged();
    Q_EMIT sizeChanged();
}

void LayerSurface::setImplicitHeight(int h)
{
    if (h == m_size.height())
        return;
    m_size.setHeight(h);
    if (m_window)
        m_window->resize(m_window->width(), std::max(1, h));
    else
        m_content->setHeight(height());
    Q_EMIT implicitSizeChanged();
    Q_EMIT sizeChanged();
}

void LayerSurface::setOutput(const QString &o)
{
    if (o == m_output)
        return;
    m_output = o;
    Q_EMIT outputChanged();
    QMetaObject::invokeMethod(this, &LayerSurface::followOutput, Qt::QueuedConnection);
}

void LayerSurface::followOutput()
{
    if (m_window && m_screen && m_screen->name() != targetName())
        destroyWindow();
    sync();
}

QString LayerSurface::targetName() const
{
    return m_output.isEmpty() ? Shell::instance()->pinnedOutput() : m_output;
}

void LayerSurface::setShown(bool s)
{
    if (s == m_shown)
        return;
    m_shown = s;
    Q_EMIT shownChanged();
    if (s) {
        sync();
        return;
    }
    QMetaObject::invokeMethod(
        this,
        [this] {
            if (m_shown)
                return;
            if (m_keepWindow && m_window)
                hideWindow();
            else
                destroyWindow();
        },
        Qt::QueuedConnection);
}

void LayerSurface::setKeepWindow(bool k)
{
    if (k == m_keepWindow)
        return;
    m_keepWindow = k;
    Q_EMIT configChanged();
    if (!k && m_window && !m_shown)
        destroyWindow();
}

void LayerSurface::setLowLatency(bool l)
{
    if (l == m_lowLatency)
        return;
    m_lowLatency = l;
    Q_EMIT configChanged();
}

void LayerSurface::hideWindow()
{
    m_window->setVisible(false);
    surfaceDestroyed();
    Shell::instance()->scheduleTrim();
}

void LayerSurface::setInputTransparent(bool t)
{
    if (t == m_inputTransparent)
        return;
    m_inputTransparent = t;
    if (m_window)
        m_window->setFlag(Qt::WindowTransparentForInput, t);
    Q_EMIT configChanged();
}

int LayerSurface::width() const
{
    if (m_window)
        return m_window->width();
    if ((m_anchors & AnchorLeft) && (m_anchors & AnchorRight))
        return screenSize().width() - m_margins.left() - m_margins.right();
    return m_size.width();
}

int LayerSurface::height() const
{
    if (m_window)
        return m_window->height();
    if ((m_anchors & AnchorTop) && (m_anchors & AnchorBottom))
        return screenSize().height() - m_margins.top() - m_margins.bottom();
    return m_size.height();
}

QScreen *LayerSurface::targetScreen() const
{
    const QString name = targetName();
    if (name.isEmpty())
        return nullptr;
    for (QScreen *screen : QGuiApplication::screens())
        if (screen->name() == name)
            return screen;
    return nullptr;
}

QSize LayerSurface::screenSize() const
{
    QScreen *screen = m_screen ? m_screen.data() : targetScreen();
    if (!screen)
        screen = QGuiApplication::primaryScreen();
    return screen ? screen->geometry().size() : QSize();
}

QString LayerSurface::screenName() const
{
    QScreen *screen = m_screen ? m_screen.data() : targetScreen();
    return screen ? screen->name() : QString();
}

void LayerSurface::screensChanged()
{
    if (m_window && (!m_screen || !QGuiApplication::screens().contains(m_screen.data())))
        destroyWindow();
    sync();
    Q_EMIT outputChanged();
}

void LayerSurface::sync()
{
    if (!m_complete)
        return;
    if (!m_shown) {
        if (m_window && !m_keepWindow)
            destroyWindow();
        return;
    }
    if (!m_window) {
        createWindow();
    } else if (!m_window->isVisible()) {
        configure();
        FrameTiming::reshown(m_window);
        m_window->setVisible(true);
        applyInput();
    }
}

void LayerSurface::createWindow()
{
    QScreen *screen = targetScreen();
    if (!screen && !targetName().isEmpty())
        return;
    m_window = new QQuickWindow;
    m_window->setObjectName(m_name);
    m_window->setColor(Qt::transparent);
    m_window->setFlags(Qt::FramelessWindowHint | Qt::WindowDoesNotAcceptFocus
                       | (m_inputTransparent ? Qt::WindowTransparentForInput : Qt::Widget));
    if (screen)
        m_window->setScreen(screen);
    m_screen = screen ? screen : QGuiApplication::primaryScreen();
    m_window->resize(std::max(1, m_size.width()), std::max(1, m_size.height()));
    m_layerWin = LayerShellQt::Window::get(m_window);
    configure();

    m_content->setParentItem(m_window->contentItem());
    m_content->setSize(m_window->size());
    connect(m_window, &QWindow::widthChanged, this, [this](int w) {
        m_content->setWidth(w);
        Q_EMIT sizeChanged();
    });
    connect(m_window, &QWindow::heightChanged, this, [this](int h) {
        m_content->setHeight(h);
        Q_EMIT sizeChanged();
    });
    m_swapped = false;
    connect(
        m_window, &QQuickWindow::frameSwapped, this,
        [this] {
            if (m_swapped)
                return;
            m_swapped = true;
            QMetaObject::invokeMethod(this, &LayerSurface::firstFrame, Qt::QueuedConnection);
        },
        Qt::DirectConnection);
    connect(m_window, &QQuickWindow::afterAnimating, this, &LayerSurface::collectBlur);
    connect(m_window, &QQuickWindow::frameSwapped, this, &LayerSurface::followInput,
            Qt::QueuedConnection);
    connect(m_window, &QWindow::activeChanged, this, &LayerSurface::keyboardArrived);
    FrameTiming::attach(m_window, m_name);
    FrameClock::attach(m_window);
    FramePacer::attachIf(m_window,
                         m_lowLatency ? FramePacer::Latency::Low : FramePacer::Latency::Usual);

    m_window->create();
    if (auto *wayland = m_window->nativeInterface<QWaylandWindowIf>()) {
        connect(wayland, &QWaylandWindowIf::surfaceCreated, this, &LayerSurface::surfaceCreated);
        connect(wayland, &QWaylandWindowIf::surfaceDestroyed, this,
                &LayerSurface::surfaceDestroyed);
    }
    m_window->setVisible(true);
    applyInput();
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
}

void LayerSurface::destroyWindow()
{
    if (!m_window)
        return;
    m_window->setVisible(false);
    surfaceDestroyed();
    m_content->setParentItem(nullptr);
    QQuickWindow *window = std::exchange(m_window, nullptr);
    m_layerWin = nullptr;
    m_takingKeyboard = false;
    m_screen = nullptr;
    delete window;
    m_content->setSize(QSizeF(width(), height()));
    Shell::instance()->scheduleTrim();
    Q_EMIT windowChanged();
    Q_EMIT sizeChanged();
}

void LayerSurface::configure()
{
    if (!m_layerWin)
        return;
    m_layerWin->setScope(Shell::instance()->namespacePrefix() + m_name);
    m_layerWin->setLayer(LayerShellQt::Window::Layer(m_layer));
    m_layerWin->setAnchors(LayerShellQt::Window::Anchors(m_anchors));
    m_layerWin->setMargins(m_margins);
    m_layerWin->setExclusiveZone(m_zone);
    const Keyboard asked = m_takingKeyboard ? KeyboardExclusive : m_keyboard;
    const Keyboard keyboard = Shell::instance()->dev() ? KeyboardNone : asked;
    m_layerWin->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivity(keyboard));
    m_layerWin->setActivateOnShow(false);
    m_layerWin->setCloseOnDismissed(false);
    if (QScreen *screen = targetScreen())
        m_layerWin->setScreen(screen);
    else
        m_layerWin->setWantsToBeOnActiveScreen(true);
}

void LayerSurface::setInputItems(const QList<QQuickItem *> &items)
{
    m_inputItems.clear();
    for (QQuickItem *item : items)
        m_inputItems.append(item);
    applyInput();
}

std::optional<QRegion> LayerSurface::inputRegion() const
{
    if (m_inputItems.isEmpty())
        return std::nullopt;
    QRegion clickable;
    for (const auto &item : std::as_const(m_inputItems)) {
        if (!item || !item->isVisible())
            continue;
        const QRectF bounds = item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
        if (bounds.width() > 0 && bounds.height() > 0)
            clickable += QRect(int(bounds.x()), int(bounds.y()), int(bounds.width()) + 1,
                               int(bounds.height()) + 1);
    }
    return clickable.isEmpty() ? QRegion(-1, -1, 1, 1) : clickable;
}

void LayerSurface::applyInput()
{
    if (!m_window || m_inputTransparent)
        return;
    m_window->setMask(inputRegion().value_or(QRegion()));
}

void LayerSurface::followInput()
{
    if (!m_window || m_inputTransparent || m_inputItems.isEmpty() || !m_window->isVisible())
        return;
    const QRegion want = inputRegion().value_or(QRegion());
    if (want != m_window->mask())
        m_window->setMask(want);
}

void LayerSurface::surfaceCreated()
{
    m_blurSent = false;
    if (m_window)
        m_effect = effectFor(m_window);
}

void LayerSurface::surfaceDestroyed()
{
    destroyEffect(std::exchange(m_effect, nullptr));
    m_blurSent = false;
}

void LayerSurface::collectBlur()
{
    if (!m_window)
        return;
    if (!m_effect && BlurManager::get()->canBlur() && !BlurArea::in(m_window).isEmpty())
        surfaceCreated();
    if (!m_effect)
        return;
    QRegion region;
    for (BlurArea *area : BlurArea::in(m_window))
        area->addTo(region);
    setBlurRegion(region);
}

void LayerSurface::setBlurRegion(const QRegion &r)
{
    if (!m_effect || (m_blurSent && r == m_blur))
        return;
    m_blur = r;
    m_blurSent = true;
    wl_compositor *wlCompositor = compositor();
    if (!wlCompositor)
        return;
    if (r.isEmpty()) {
        ext_background_effect_surface_v1_set_blur_region(m_effect, nullptr);
        return;
    }
    wl_region *region = wl_compositor_create_region(wlCompositor);
    for (const QRect &rect : r)
        wl_region_add(region, rect.x(), rect.y(), rect.width(), rect.height());
    ext_background_effect_surface_v1_set_blur_region(m_effect, region);
    wl_region_destroy(region);
}
