#include "shell.h"

#include <QBuffer>
#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJSEngine>
#include <QKeyEvent>
#include <QMimeData>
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
#include "fileoffer.h"
#include "frametiming.h"
#include "keptselection.h"
#include "layersurface.h"
#include "measurementswitches.h"
#include "spring.h"

using namespace Qt::StringLiterals;

namespace {

constexpr std::array kFileClipboardTypes{"x-special/gnome-copied-files"_L1, "text/uri-list"_L1,
                                         "application/x-kde-cutselection"_L1,
                                         "text/plain;charset=utf-8"_L1, "text/plain"_L1};

constexpr auto kFilesOffer = "filesOffer";
struct PictureType {
    QLatin1StringView type;
    QLatin1StringView extension;
};
constexpr std::array kPastedPictureTypes{PictureType{"image/png"_L1, "png"_L1}, PictureType{"image/jpeg"_L1, "jpg"_L1},
                                         PictureType{"image/gif"_L1, "gif"_L1}, PictureType{"image/webp"_L1, "webp"_L1}};
constexpr auto kPastedFolder = "/mars/pasted"_L1;
constexpr auto kLinkedScreenPrefix = "MARSLINK-"_L1;
constexpr std::chrono::hours kPastedKeptFor{24};
constexpr std::chrono::milliseconds kTrimAfterLastClose{500};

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
    connect(app, &QCoreApplication::aboutToQuit, this, &KeptClipboard::settleBeforeQuit);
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
    const bool linkedScreen = screen->name().startsWith(kLinkedScreenPrefix);
    return dev() || !headless || linkedScreen;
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

void Shell::screenResized()
{
    for (LayerSurface *surface : std::as_const(m_surfaces))
        surface->screenResized();
}

void Shell::screensChanged()
{
    for (const QScreen *screen : QGuiApplication::screens())
        connect(screen, &QScreen::geometryChanged, this, &Shell::screenResized,
                Qt::UniqueConnection);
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

void Shell::registerIcon(const QString &output, const QString &panel, QQuickItem *item,
                         bool atEnd)
{
    m_iconsByOutput[output][panel] = {item, atEnd};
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
    const Icon registered = m_iconsByOutput.value(barOutput).value(panel);
    QQuickItem *item = registered.item;
    if (!iconShowing(item) || !m_barVisible)
        return {{u"end"_s, registered.atEnd}};
    const QRectF icon = sceneRect(item);
    const double pointer = m_pointer.value(barOutput, -1);
    const bool pointerOnIcon = pointer >= icon.left() && pointer <= icon.right();
    return {{u"left"_s, icon.left()},
            {u"width"_s, icon.width()},
            {u"screen"_s, item->window()->width()},
            {u"aim"_s, pointerOnIcon ? pointer : icon.center().x()},
            {u"end"_s, registered.atEnd}};
}

QString Shell::panelAt(const QString &output, double x, double y) const
{
    if (!m_barVisible || y < 0)
        return {};
    const auto icons = m_iconsByOutput.value(output);
    for (auto it = icons.begin(); it != icons.end(); ++it) {
        QQuickItem *item = it.value().item;
        if (!iconShowing(item) || y >= item->window()->height())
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

void Shell::afterLeavingLayersReleaseKeyboard(const std::function<void()> &then)
{
    for (LayerSurface *surface : std::as_const(m_surfaces))
        surface->releaseKeyboardIfLeaving();
    if (std::ranges::none_of(m_surfaces, &LayerSurface::holdsKeyboardWhileLeaving)) {
        then();
        return;
    }
    connect(this, &Shell::leavingLayersReleasedKeyboard, this, then, Qt::SingleShotConnection);
}

void Shell::leavingLayerLostKeyboard()
{
    if (std::ranges::none_of(m_surfaces, &LayerSurface::holdsKeyboardWhileLeaving))
        Q_EMIT leavingLayersReleasedKeyboard();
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

namespace {

constexpr QChar BYTES_MARK = QChar(0);

QByteArray pathBytes(const QString &path)
{
    if (path.startsWith(BYTES_MARK))
        return QByteArray::fromPercentEncoding(path.mid(1).toUtf8());
    return path.toUtf8();
}

struct Utf8Run {
    qsizetype length;
    bool valid;
};

Utf8Run utf8Run(const QByteArray &bytes, qsizetype at)
{
    const auto lead = static_cast<unsigned char>(bytes[at]);
    if (lead < 0x80)
        return {1, true};
    qsizetype length = 0;
    unsigned char low = 0x80;
    unsigned char high = 0xBF;
    if (lead >= 0xC2 && lead <= 0xDF) {
        length = 2;
    } else if (lead >= 0xE0 && lead <= 0xEF) {
        length = 3;
        low = lead == 0xE0 ? 0xA0 : 0x80;
        high = lead == 0xED ? 0x9F : 0xBF;
    } else if (lead >= 0xF0 && lead <= 0xF4) {
        length = 4;
        low = lead == 0xF0 ? 0x90 : 0x80;
        high = lead == 0xF4 ? 0x8F : 0xBF;
    } else {
        return {1, false};
    }
    qsizetype taken = 1;
    while (taken < length && at + taken < bytes.size()) {
        const auto next = static_cast<unsigned char>(bytes[at + taken]);
        if (next < (taken == 1 ? low : 0x80) || next > (taken == 1 ? high : 0xBF))
            break;
        ++taken;
    }
    return {taken, taken == length};
}

QString markedBytes(const QByteArray &bytes)
{
    QByteArray out;
    for (qsizetype at = 0; at < bytes.size();) {
        const Utf8Run run = utf8Run(bytes, at);
        if (!run.valid)
            out += bytes.mid(at, run.length).toPercentEncoding();
        else if (bytes[at] == '%')
            out += "%25";
        else
            out += bytes.mid(at, run.length);
        at += run.length;
    }
    return BYTES_MARK + QString::fromUtf8(out);
}

QString shownText(const QByteArray &bytes)
{
    QByteArray out;
    for (qsizetype at = 0; at < bytes.size();) {
        const Utf8Run run = utf8Run(bytes, at);
        out += run.valid ? bytes.mid(at, run.length) : QByteArrayLiteral("\xEF\xBF\xBD");
        at += run.length;
    }
    return QString::fromUtf8(out);
}

QString wirePath(const QByteArray &bytes)
{
    const QString text = QString::fromUtf8(bytes);
    if (text.toUtf8() == bytes)
        return text;
    return markedBytes(bytes);
}

}

QUrl Shell::fileUrl(const QString &path) const
{
    if (path.isEmpty())
        return {};
    return QUrl::fromEncoded("file://" + pathBytes(path).toPercentEncoding("/"));
}

QString Shell::localPath(const QUrl &url) const
{
    if (!url.isLocalFile())
        return {};
    if (!url.host().isEmpty() && url.host() != u"localhost")
        return {};
    return wirePath(QByteArray::fromPercentEncoding(url.path(QUrl::FullyEncoded).toUtf8()));
}

QString Shell::parentPath(const QString &path) const
{
    const QByteArray bytes = pathBytes(path);
    const qsizetype cut = bytes.lastIndexOf('/');
    return cut > 0 ? wirePath(bytes.left(cut)) : u"/"_s;
}

QString Shell::shownPath(const QString &path) const
{
    return shownText(pathBytes(path));
}

bool Shell::pathWithin(const QString &path, const QString &folder) const
{
    if (path.isEmpty() || folder.isEmpty())
        return false;
    const QByteArray inner = pathBytes(path);
    const QByteArray outer = pathBytes(folder);
    return inner == outer || inner.startsWith(outer.endsWith('/') ? outer : outer + '/');
}

bool Shell::copyFile(const QString &path) const
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return false;
    const QUrl url = QUrl::fromLocalFile(path);
    fileoffer::Offer offer = fileoffer::ofImage(path, file.readAll());
    offer.append({u"x-special/gnome-copied-files"_s, "copy\n" + url.toEncoded()});
    std::unique_ptr<QMimeData> data = fileoffer::mimeData(offer);
    data->setUrls({url});
    QGuiApplication::clipboard()->setMimeData(data.release());
    return true;
}

void Shell::offerFiles(const QVariantMap &types, const QString &imagePath) const
{
    const QString mark = fileoffer::newMark();
    std::unique_ptr<QMimeData> data = fileoffer::mimeData(fileoffer::ofFiles(types, imagePath));
    data->setData(fileoffer::markType(mark), mark.toUtf8());
    data->setProperty(kFilesOffer, QVariantMap{{u"types"_s, types},
                                               {u"image"_s, imagePath},
                                               {u"mark"_s, mark}});
    QGuiApplication::clipboard()->setMimeData(data.release());
}

QVariantMap Shell::ownFilesOffer() const
{
    const QClipboard *clipboard = QGuiApplication::clipboard();
    if (!clipboard->ownsClipboard())
        return {};
    return clipboard->mimeData()->property(kFilesOffer).toMap();
}

void Shell::keepFiles(const QVariantMap &types, const QString &imagePath, const QString &mark)
{
    delete m_kept;
    auto *kept = new KeptSelection({types, imagePath, mark}, this);
    m_kept = kept;
    connect(kept, &KeptSelection::ended, this, [this, kept] { forgetKeptFiles(kept); });
}

void Shell::dropFiles(const QVariantMap &types)
{
    if (m_kept && m_kept->holds(types))
        forgetKeptFiles(m_kept);
}

void Shell::forgetKeptFiles(KeptSelection *kept)
{
    if (kept != m_kept)
        return;
    m_kept->deleteLater();
    m_kept = nullptr;
    scheduleTrim();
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
