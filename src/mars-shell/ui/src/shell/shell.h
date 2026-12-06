#pragma once

#include <QCoreApplication>
#include <QHash>
#include <QObject>
#include <QPointer>
#include <QQuickItem>
#include <QRectF>
#include <QSet>
#include <QTimer>
#include <QUrl>
#include <QtQml/qqmlregistration.h>
#include <functional>

class KeptSelection;
class LayerSurface;
class QScreen;
class QJSEngine;
class QQmlEngine;

class Shell : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(bool dev READ dev CONSTANT)
    Q_PROPERTY(QString profile READ profile CONSTANT)
    Q_PROPERTY(QString pinnedOutput READ pinnedOutput CONSTANT)
    Q_PROPERTY(QString barOf READ barOf CONSTANT)
    Q_PROPERTY(QStringList outputs READ outputs NOTIFY outputsChanged)
    Q_PROPERTY(QStringList bareOutputs READ bareOutputs NOTIFY outputsChanged)
    Q_PROPERTY(QString focusedOutput READ focusedOutput WRITE setFocusedOutput NOTIFY focusedOutputChanged)
    Q_PROPERTY(QStringList shown READ shownList NOTIFY shownChanged)
    Q_PROPERTY(bool gallery READ gallery CONSTANT)
    Q_PROPERTY(bool trace READ trace CONSTANT)
    Q_PROPERTY(bool timing READ timing CONSTANT)
    Q_PROPERTY(bool barVisible READ barVisible WRITE setBarVisible NOTIFY barVisibleChanged)
    Q_PROPERTY(qint64 pid READ pid CONSTANT)
public:
    static Shell *instance();
    static Shell *create(QQmlEngine *, QJSEngine *);

    struct Options {
        QString profile = QStringLiteral("live"), output, barOf;
        bool gallery = false;
    };
    void configure(const Options &options);

    bool dev() const { return m_options.profile == u"dev"; }
    QString profile() const { return m_options.profile; }
    QString pinnedOutput() const { return m_options.output; }
    QString barOf() const { return m_options.barOf; }
    bool gallery() const { return m_options.gallery; }
    qint64 pid() const { return QCoreApplication::applicationPid(); }
    bool trace() const;
    bool timing() const;
    Q_INVOKABLE void mark(QQuickItem *item, const QString &tag) const;
    Q_INVOKABLE int envInt(const QString &name, int fallback) const;
    Q_INVOKABLE double now() const;
    QStringList outputs() const { return m_outputs; }
    QStringList bareOutputs() const { return m_bareOutputs; }
    QString focusedOutput() const;
    void setFocusedOutput(const QString &output);
    static QScreen *screenNamed(const QString &name);
    QStringList shownList() const;

    Q_INVOKABLE void setShown(const QString &surface, bool on);
    Q_INVOKABLE bool isShown(const QString &surface) const { return m_shown.contains(surface); }
    Q_INVOKABLE void log(const QString &message) const;
    Q_INVOKABLE QString clipboardText() const;
    Q_INVOKABLE bool copyFile(const QString &path) const;
    Q_INVOKABLE void offerFiles(const QVariantMap &types, const QString &imagePath) const;
    Q_INVOKABLE QVariantMap ownFilesOffer() const;
    Q_INVOKABLE void keepFiles(const QVariantMap &types, const QString &imagePath,
                               const QString &mark);
    Q_INVOKABLE void dropFiles(const QVariantMap &types);
    Q_INVOKABLE QVariantMap clipboardFiles() const;
    Q_INVOKABLE QString pastedPicture() const;
    Q_INVOKABLE void clearClipboardHolding(const QVariantMap &types) const;
    Q_INVOKABLE QUrl fileUrl(const QString &path) const;
    Q_INVOKABLE QString localPath(const QUrl &url) const;
    Q_INVOKABLE QString parentPath(const QString &path) const;
    Q_INVOKABLE QString shownPath(const QString &path) const;
    Q_INVOKABLE bool pathWithin(const QString &path, const QString &folder) const;
    Q_INVOKABLE double devicePixelRatio(QQuickItem *item) const;

    Q_INVOKABLE void registerIcon(const QString &output, const QString &panel, QQuickItem *item,
                                  bool atEnd);
    Q_INVOKABLE void setPointer(const QString &output, double x);
    Q_INVOKABLE QVariantMap iconSpan(const QString &output, const QString &panel) const;
    Q_INVOKABLE QString panelAt(const QString &output, double x, double y) const;
    Q_INVOKABLE void setBarVisible(bool visible);
    Q_INVOKABLE void dispatch(const QString &verb, const QString &panel,
                              const QStringList &args = {});
    Q_INVOKABLE void forwardKey(QQuickItem *target, QObject *event);
    bool barVisible() const { return m_barVisible; }

    Q_INVOKABLE void scheduleTrim();

    void addSurface(LayerSurface *surface);
    void removeSurface(LayerSurface *surface);
    void afterLeavingLayersReleaseKeyboard(const std::function<void()> &then);
    void leavingLayerLostKeyboard();
    QString namespacePrefix() const { return QStringLiteral("mars-"); }

Q_SIGNALS:
    void outputsChanged();
    void focusedOutputChanged();
    void shownChanged();
    void barVisibleChanged();
    void requested(const QString &verb, const QString &panel, const QStringList &args);
    void leavingLayersReleasedKeyboard();

private:
    explicit Shell(QObject *parent = nullptr);
    void screensChanged();
    void screenResized();
    bool dresses(const QScreen *screen) const;
    void forgetKeptFiles(KeptSelection *kept);

    Options m_options;
    QStringList m_outputs, m_bareOutputs;
    QString m_focusedOutput;
    QSet<QString> m_shown;
    QSet<LayerSurface *> m_surfaces;
    struct Icon
    {
        QPointer<QQuickItem> item;
        bool atEnd = true;
    };
    QHash<QString, QHash<QString, Icon>> m_iconsByOutput;
    QHash<QString, double> m_pointer;
    QTimer m_trim;
    KeptSelection *m_kept = nullptr;
    bool m_barVisible = true;
};
