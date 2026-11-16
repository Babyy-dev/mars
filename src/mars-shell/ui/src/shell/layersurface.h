#pragma once

#include <optional>

#include <QMargins>
#include <QObject>
#include <QPointer>
#include <QQmlListProperty>
#include <QQmlParserStatus>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRegion>
#include <QtQml/qqmlregistration.h>

class QQuickWindow;
class QScreen;
class QWindow;
namespace LayerShellQt { class Window; }
struct ext_background_effect_surface_v1;
struct wl_surface;

class LayerSurface : public QObject, public QQmlParserStatus
{
    Q_OBJECT
    QML_ELEMENT
    Q_INTERFACES(QQmlParserStatus)
    Q_CLASSINFO("DefaultProperty", "data")
    Q_PROPERTY(QQmlListProperty<QObject> data READ data)
    Q_PROPERTY(QQuickItem *contentItem READ contentItem CONSTANT)
    Q_PROPERTY(QString name READ name WRITE setName NOTIFY configChanged)
    Q_PROPERTY(Layer layer READ layer WRITE setLayer NOTIFY configChanged)
    Q_PROPERTY(int anchors READ anchors WRITE setAnchors NOTIFY configChanged)
    Q_PROPERTY(int marginTop READ marginTop WRITE setMarginTop NOTIFY marginsChanged)
    Q_PROPERTY(int marginLeft READ marginLeft WRITE setMarginLeft NOTIFY marginsChanged)
    Q_PROPERTY(int marginRight READ marginRight WRITE setMarginRight NOTIFY marginsChanged)
    Q_PROPERTY(int marginBottom READ marginBottom WRITE setMarginBottom NOTIFY marginsChanged)
    Q_PROPERTY(int exclusiveZone READ exclusiveZone WRITE setExclusiveZone NOTIFY configChanged)
    Q_PROPERTY(int implicitWidth READ implicitWidth WRITE setImplicitWidth NOTIFY implicitSizeChanged)
    Q_PROPERTY(int implicitHeight READ implicitHeight WRITE setImplicitHeight NOTIFY implicitSizeChanged)
    Q_PROPERTY(Keyboard keyboard READ keyboard WRITE setKeyboard NOTIFY configChanged)
    Q_PROPERTY(QString output READ output WRITE setOutput NOTIFY outputChanged)
    Q_PROPERTY(bool shown READ shown WRITE setShown NOTIFY shownChanged)
    Q_PROPERTY(bool inputTransparent READ inputTransparent WRITE setInputTransparent NOTIFY configChanged)
    Q_PROPERTY(bool keepWindow READ keepWindow WRITE setKeepWindow NOTIFY configChanged)
    Q_PROPERTY(bool lowLatency READ lowLatency WRITE setLowLatency NOTIFY configChanged)
    Q_PROPERTY(QQuickWindow *window READ window NOTIFY windowChanged)
    Q_PROPERTY(int width READ width NOTIFY sizeChanged)
    Q_PROPERTY(int height READ height NOTIFY sizeChanged)
    Q_PROPERTY(QSize screenSize READ screenSize NOTIFY outputChanged)
    Q_PROPERTY(QString screenName READ screenName NOTIFY windowChanged)
public:
    enum Layer { Background = 0, Bottom = 1, Top = 2, Overlay = 3 };
    Q_ENUM(Layer)
    enum Anchor { AnchorTop = 1, AnchorBottom = 2, AnchorLeft = 4, AnchorRight = 8 };
    Q_ENUM(Anchor)
    enum Keyboard { KeyboardNone = 0, KeyboardExclusive = 1, KeyboardOnDemand = 2 };
    Q_ENUM(Keyboard)

    explicit LayerSurface(QObject *parent = nullptr);
    ~LayerSurface() override;

    QQmlListProperty<QObject> data();
    QQuickItem *contentItem() const { return m_content; }
    QString name() const { return m_name; }
    void setName(const QString &n);
    Layer layer() const { return m_layer; }
    void setLayer(Layer l);
    int anchors() const { return m_anchors; }
    void setAnchors(int a);
    int marginTop() const { return m_margins.top(); }
    int marginLeft() const { return m_margins.left(); }
    int marginRight() const { return m_margins.right(); }
    int marginBottom() const { return m_margins.bottom(); }
    void setMarginTop(int v);
    void setMarginLeft(int v);
    void setMarginRight(int v);
    void setMarginBottom(int v);
    int exclusiveZone() const { return m_zone; }
    void setExclusiveZone(int z);
    int implicitWidth() const { return m_size.width(); }
    int implicitHeight() const { return m_size.height(); }
    void setImplicitWidth(int w);
    void setImplicitHeight(int h);
    Keyboard keyboard() const { return m_keyboard; }
    void setKeyboard(Keyboard k);
    QString output() const { return m_output; }
    void setOutput(const QString &o);
    bool shown() const { return m_shown; }
    void setShown(bool s);
    bool inputTransparent() const { return m_inputTransparent; }
    bool keepWindow() const { return m_keepWindow; }
    void setKeepWindow(bool k);
    bool lowLatency() const { return m_lowLatency; }
    void setLowLatency(bool l);
    void setInputTransparent(bool t);
    QQuickWindow *window() const { return m_window; }
    int width() const;
    int height() const;
    QSize screenSize() const;
    QString screenName() const;

    Q_INVOKABLE void setInputItems(const QList<QQuickItem *> &items);
    Q_INVOKABLE void takeKeyboard();
    void setBlurRegion(const QRegion &r);

    void classBegin() override {}
    void componentComplete() override;

    void screensChanged();

Q_SIGNALS:
    void configChanged();
    void marginsChanged();
    void implicitSizeChanged();
    void outputChanged();
    void shownChanged();
    void windowChanged();
    void sizeChanged();
    void firstFrame();

private:
    static void dataAppend(QQmlListProperty<QObject> *, QObject *);
    static qsizetype dataCount(QQmlListProperty<QObject> *);
    static QObject *dataAt(QQmlListProperty<QObject> *, qsizetype);
    static void dataClear(QQmlListProperty<QObject> *);

    QScreen *targetScreen() const;
    QString targetName() const;
    template <typename T> void setConfig(T &member, const T &value);
    void setMargins(const QMargins &margins);
    void sync();
    void followOutput();
    void createWindow();
    void destroyWindow();
    void hideWindow();
    void configure();
    void applyInput();
    void followInput();
    std::optional<QRegion> inputRegion() const;
    void surfaceCreated();
    void surfaceDestroyed();
    void collectBlur();
    void keyboardArrived();

    QQuickItem *m_content;
    QList<QObject *> m_data;
    QString m_name, m_output;
    Layer m_layer = Overlay;
    int m_anchors = 0;
    QMargins m_margins;
    int m_zone = -1;
    QSize m_size;
    Keyboard m_keyboard = KeyboardNone;
    bool m_takingKeyboard = false;
    bool m_keepWindow = false;
    bool m_lowLatency = false;
    bool m_shown = false, m_inputTransparent = false, m_complete = false, m_swapped = false;
    QList<QPointer<QQuickItem>> m_inputItems;
    QQuickWindow *m_window = nullptr;
    LayerShellQt::Window *m_layerWin = nullptr;
    QPointer<QScreen> m_screen;
    ext_background_effect_surface_v1 *m_effect = nullptr;
    QRegion m_blur;
    bool m_blurSent = false;
};
