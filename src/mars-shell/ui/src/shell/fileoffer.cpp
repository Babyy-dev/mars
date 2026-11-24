#include "fileoffer.h"

#include <QBuffer>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QImageReader>
#include <QMimeData>
#include <QMimeDatabase>
#include <QUuid>

using namespace Qt::StringLiterals;

namespace fileoffer {

namespace {

constexpr auto kPng = "image/png"_L1;
constexpr qint64 kChunkBytes = 64 * 1024;
constexpr auto kMarkTypePrefix = "application/x-mars-offer-"_L1;

QString originalType(const QString &path)
{
    return QMimeDatabase().mimeTypeForFile(path).name();
}

}

Offer ofImage(const QString &path, const QByteArray &bytes)
{
    const QByteArray png = pngOf(path);
    if (png.isEmpty())
        return {};
    Offer offer{{kPng, png}};
    const QString type = originalType(path);
    if (type != kPng)
        offer.append({type, bytes});
    return offer;
}

Offer ofFiles(const QVariantMap &types, const QString &imagePath)
{
    Offer offer;
    if (!imagePath.isEmpty() && !QImageReader::imageFormat(imagePath).isEmpty()) {
        QFile file(imagePath);
        if (file.open(QIODevice::ReadOnly))
            offer = ofImage(imagePath, file.readAll());
    }
    for (auto type = types.cbegin(); type != types.cend(); ++type)
        offer.append({type.key(), type.value().toString().toUtf8()});
    return offer;
}

QByteArray bytesOf(const Offer &offer, const QString &type)
{
    for (const auto &[offered, bytes] : offer)
        if (offered == type)
            return bytes;
    return {};
}

std::unique_ptr<QMimeData> mimeData(const Offer &offer)
{
    auto data = std::make_unique<QMimeData>();
    for (const auto &[type, bytes] : offer)
        data->setData(type, bytes);
    return data;
}

QStringList imageTypes(const QString &path)
{
    if (path.isEmpty() || !QFileInfo(path).isFile() || !QImageReader(path).canRead())
        return {};
    const QString type = originalType(path);
    return type == kPng ? QStringList{kPng} : QStringList{kPng, type};
}

bool isPng(const QString &type)
{
    return type == kPng;
}

constexpr int kFastPngQuality = 90;

QByteArray pngOf(const QString &path)
{
    if (!QFileInfo(path).isFile())
        return {};
    const QImage image = QImageReader(path).read();
    if (image.isNull())
        return {};
    QByteArray png;
    QBuffer buffer(&png);
    image.save(&buffer, "PNG", kFastPngQuality);
    return png;
}

bool isOriginalType(const QString &path, const QString &type)
{
    return QFileInfo(path).isFile() && type == originalType(path);
}

void streamFile(const QString &path, QIODevice &to)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return;
    while (!file.atEnd()) {
        const QByteArray chunk = file.read(kChunkBytes);
        if (chunk.isEmpty() || to.write(chunk) != chunk.size())
            return;
    }
}

QString newMark()
{
    return QUuid::createUuid().toString(QUuid::WithoutBraces);
}

QString markType(const QString &mark)
{
    return kMarkTypePrefix + mark;
}

}
