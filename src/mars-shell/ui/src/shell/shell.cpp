#include "shell.h"

#include <QBuffer>
#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QJSEngine>
#include <QKeyEvent>
#include <QMimeData>
#include <QMimeDatabase>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QSaveFile>
#include <QScreen>
#include <QStandardPaths>
#include <QUrl>
#include <QVariantMap>
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdio>
#include <malloc.h>

#include "core/client.h"
#include "frametiming.h"
#include "layersurface.h"
#include "measurementswitches.h"
#include "spring.h"

using namespace Qt::StringLiterals;

namespace {

constexpr std::array kFileClipboardTypes{"x-special/gnome-copied-files"_L1, "text/uri-list"_L1,
                                         "application/x-kde-cutselection"_L1,
                                         "text/plain;charset=utf-8"_L1, "text/plain"_L1};
struct PictureType {
    QLatin1StringView type;
    QLatin1StringView extension;
};
constexpr std::array kPastedPictureTypes{PictureType{"image/png"_L1, "png"_L1}, PictureType{"image/jpeg"_L1, "jpg"_L1},
                                         PictureType{"image/gif"_L1, "gif"_L1}, PictureType{"image/webp"_L1, "webp"_L1}};
constexpr auto kPastedFolder = "/mars/pasted"_L1;
constexpr std::chrono::hours kPastedKeptFor{24};

void addImage(QMimeData &data, const QString &path, const QByteArray &bytes)
{
    const QImage image = QImageReader(path).read();
    if (image.isNull())
        return;
    QByteArray png;
    QBuffer buffer(&png);
    image.save(&buffer, "PNG");
    data.setData(u"image/png"_s, png);
    const QString type = QMimeDatabase().mimeTypeForFileNameAndData(path, bytes).name();
    if (type != u"image/png")
        data.setData(type, bytes);
}

constexpr std::chrono::milliseconds kTrimAfterLastClose{500};
constexpr double kBarHeight = 30;

bool iconShowing(QQuickItem *item)
{
    if (!item || !item->isVisible() || !item->window() || !item->window()->isVisible())
        return false;
    const QVariant shown = item->property("iconShown");
    return !shown.isValid() || shown.toBool();
}

QRectF sceneRect(QQuickItem *item)
{
    return item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
}

}

Shell *Shell::instance()
{
    static Shell *shell = new Shell(QCoreApplication::instance());
    return shell;
}

Shell *Shell::create(QQmlEngine *, QJSEngine *)
{
    QJSEngine::setObjectOwnership(instance(), QJSEngine::CppOwnership);
    return instance();
}

Shell::Shell(QObject *parent) : QObject(parent)
{
    m_trim.setSingleShot(true);
    m_trim.setInterval(kTrimAfterLastClose);
    connect(&m_trim, &QTimer::timeout, this, [] { malloc_trim(0); });
    auto *app = qGuiApp;
    connect(app, &QGuiApplication::screenAdded, this, &Shell::screensChanged);
    connect(app, &QGuiApplication::screenRemoved, this, &Shell::screensChanged,
            Qt::QueuedConnection);
}

void Shell::configure(const Options &options)
{
    m_options = options;
    screensChanged();
}

void Shell::log(const QString &message) const
{
    std::fprintf(stderr, "mars-ui: %s\n", qPrintable(message));
}

double Shell::now() const
{
    return monotonicNow();
}

double Shell::devicePixelRatio(QQuickItem *item) const
{
    if (item && item->window())
        return item->window()->effectiveDevicePixelRatio();
    return qGuiApp->devicePixelRatio();
}

bool Shell::dresses(const QScreen *screen) const
{
    if (!m_options.output.isEmpty())
        return screen->name() == m_options.output;
    const bool headless = screen->manufacturer().isEmpty() && screen->model().isEmpty();
    return dev() || !headless;
}

QString Shell::focusedOutput() const
{
    const bool usable = screenNamed(m_focusedOutput) && !m_bareOutputs.contains(m_focusedOutput);
    return usable ? m_focusedOutput : QString();
}

QScreen *Shell::screenNamed(const QString &name)
{
    if (name.isEmpty())
        return nullptr;
    for (QScreen *screen : QGuiApplication::screens())
        if (screen->name() == name)
            return screen;
    return nullptr;
}

void Shell::setFocusedOutput(const QString &output)
{
    if (output == m_focusedOutput)
        return;
    m_focusedOutput = output;
    Q_EMIT focusedOutputChanged();
}

void Shell::screensChanged()
{
    for (LayerSurface *surface : std::as_const(m_surfaces))
        surface->screensChanged();
    QStringList dressed, bare;
    for (const QScreen *screen : QGuiApplication::screens()) {
        if (dresses(screen))
            dressed.append(screen->name());
        else if (m_options.output.isEmpty())
            bare.append(screen->name());
    }
    if (dressed == m_outputs && bare == m_bareOutputs)
        return;
    m_outputs = dressed;
    m_bareOutputs = bare;
    Q_EMIT outputsChanged();
    scheduleTrim();
}

QStringList Shell::shownList() const
{
    QStringList names(m_shown.begin(), m_shown.end());
    names.sort();
    return names;
}

void Shell::setShown(const QString &surface, bool on)
{
    if (m_shown.contains(surface) == on)
        return;
    if (on)
        m_shown.insert(surface);
    else
        m_shown.remove(surface);
    CoreClient::instance()->setShown(shownList());
    Q_EMIT shownChanged();
}

void Shell::setBarVisible(bool visible)
{
    if (visible == m_barVisible)
        return;
    m_barVisible = visible;
    Q_EMIT barVisibleChanged();
}

void Shell::dispatch(const QString &verb, const QString &panel, const QStringList &args)
{
    Q_EMIT requested(verb, panel, args);
}

void Shell::registerIcon(const QString &output, const QString &panel, QQuickItem *item)
{
    m_iconsByOutput[output][panel] = item;
}

void Shell::setPointer(const QString &output, double x)
{
    m_pointer[output] = x;
}

QVariantMap Shell::iconSpan(const QString &output, const QString &panel) const
{
    QString barOutput = output;
    if (barOutput.isEmpty() || !m_iconsByOutput.contains(barOutput))
        barOutput = m_iconsByOutput.isEmpty() ? QString() : m_iconsByOutput.constBegin().key();
    QQuickItem *item = m_iconsByOutput.value(barOutput).value(panel);
    if (!iconShowing(item) || !m_barVisible)
        return {};
    const QRectF icon = sceneRect(item);
    const double pointer = m_pointer.value(barOutput, -1);
    const bool pointerOnIcon = pointer >= icon.left() && pointer <= icon.right();
    return {{u"left"_s, icon.left()},
            {u"width"_s, icon.width()},
            {u"screen"_s, item->window()->width()},
            {u"aim"_s, pointerOnIcon ? pointer : icon.center().x()}};
}

QString Shell::panelAt(const QString &output, double x, double y) const
{
    if (!m_barVisible || y < 0 || y >= kBarHeight)
        return {};
    const auto icons = m_iconsByOutput.value(output);
    for (auto it = icons.begin(); it != icons.end(); ++it) {
        QQuickItem *item = it.value();
        if (!iconShowing(item))
            continue;
        const QRectF icon = sceneRect(item);
        if (icon.left() <= x && x < icon.right())
            return it.key();
    }
    return {};
}

bool Shell::trace() const
{
    return MeasurementSwitches::get().trace;
}

bool Shell::timing() const
{
    return FrameTiming::enabled();
}

void Shell::mark(QQuickItem *item, const QString &tag) const
{
    FrameTiming::mark(item, tag);
}

int Shell::envInt(const QString &name, int fallback) const
{
    bool set = false;
    const int value = qEnvironmentVariableIntValue(name.toLatin1().constData(), &set);
    return set ? value : fallback;
}

void Shell::scheduleTrim()
{
    m_trim.start();
}

void Shell::addSurface(LayerSurface *surface)
{
    m_surfaces.insert(surface);
}

void Shell::removeSurface(LayerSurface *surface)
{
    m_surfaces.remove(surface);
}

void Shell::forwardKey(QQuickItem *target, QObject *event)
{
    if (!target || !event)
        return;
    QKeyEvent press(QEvent::KeyPress, event->property("key").toInt(),
                    Qt::KeyboardModifiers(event->property("modifiers").toInt()),
                    event->property("text").toString(),
                    event->property("isAutoRepeat").toBool());
    QCoreApplication::sendEvent(target, &press);
}

QString Shell::clipboardText() const
{
    return QGuiApplication::clipboard()->text();
}

QUrl Shell::fileUrl(const QString &path) const
{
    return path.isEmpty() ? QUrl() : QUrl::fromLocalFile(path);
}

QString Shell::localPath(const QUrl &url) const
{
    if (!url.isLocalFile())
        return {};
    QUrl local = url;
    if (local.host() == u"localhost")
        local.setHost({});
    return local.toLocalFile();
}

bool Shell::copyFile(const QString &path) const
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return false;
    const QByteArray bytes = file.readAll();
    const QUrl url = QUrl::fromLocalFile(path);
    auto *data = new QMimeData;
    addImage(*data, path, bytes);
    data->setUrls({url});
    data->setData(u"x-special/gnome-copied-files"_s, "copy\n" + url.toEncoded());
    QGuiApplication::clipboard()->setMimeData(data);
    return true;
}

void Shell::offerFiles(const QVariantMap &types, const QString &imagePath) const
{
    auto *data = new QMimeData;
    if (!imagePath.isEmpty()) {
        QFile file(imagePath);
        if (file.open(QIODevice::ReadOnly))
            addImage(*data, imagePath, file.readAll());
    }
    for (auto type = types.cbegin(); type != types.cend(); ++type)
        data->setData(type.key(), type.value().toString().toUtf8());
    QGuiApplication::clipboard()->setMimeData(data);
}

QVariantMap Shell::clipboardFiles() const
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    QVariantMap types;
    if (!data)
        return types;
    for (const QLatin1StringView type : kFileClipboardTypes) {
        const QString name(type);
        if (data->hasFormat(name))
            types.insert(name, QString::fromUtf8(data->data(name)));
    }
    return types;
}

QString Shell::pastedPicture() const
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    if (!data)
        return {};
    QByteArray bytes;
    QLatin1StringView extension;
    for (const QString &format : data->formats()) {
        const auto known = std::ranges::find(kPastedPictureTypes, format, &PictureType::type);
        if (known == kPastedPictureTypes.end())
            continue;
        bytes = data->data(format);
        extension = known->extension;
        if (!bytes.isEmpty())
            break;
    }
    if (bytes.isEmpty() && data->hasImage()) {
        QBuffer buffer(&bytes);
        buffer.open(QIODevice::WriteOnly);
        qvariant_cast<QImage>(data->imageData()).save(&buffer, "PNG");
        extension = "png"_L1;
    }
    if (bytes.isEmpty())
        return {};
    const QString folder = QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation) + kPastedFolder;
    QDir dir(folder);
    if (!dir.mkpath(u"."_s))
        return {};
    const QDateTime now = QDateTime::currentDateTime();
    const QDateTime cutoff = now.addSecs(-std::chrono::duration_cast<std::chrono::seconds>(kPastedKeptFor).count());
    for (const QFileInfo &old : dir.entryInfoList(QDir::Files))
        if (old.lastModified() < cutoff)
            QFile::remove(old.filePath());
    const QString stem = u"Pasted "_s + now.toString(u"yyyy-MM-dd HH.mm.ss"_s);
    QString path = dir.filePath(stem + u'.' + extension);
    for (int count = 2; QFile::exists(path); ++count)
        path = dir.filePath(stem + u' ' + QString::number(count) + u'.' + extension);
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit())
        return {};
    return path;
}

void Shell::clearClipboardHolding(const QVariantMap &types) const
{
    if (!types.isEmpty() && clipboardFiles() == types)
        QGuiApplication::clipboard()->clear();
}
