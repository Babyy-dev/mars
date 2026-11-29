#include "blurhashimage.h"

#include <QUrl>
#include <algorithm>
#include <cmath>
#include <numbers>
#include <optional>
#include <span>
#include <vector>

namespace {

constexpr QStringView kDigits =
    u"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";
constexpr int kBase = 83;
constexpr qsizetype kHeaderDigits = 6;
constexpr qsizetype kAverageAt = 2;
constexpr qsizetype kAverageDigits = 4;
constexpr qsizetype kComponentDigits = 2;
constexpr int kComponentsPerAxis = 9;
constexpr int kComponentLevels = 19;
constexpr double kComponentLevelMiddle = 9.0;
constexpr double kMaximumSteps = 166.0;
constexpr int kChannelMax = 255;
constexpr int kRedShift = 16;
constexpr int kGreenShift = 8;
constexpr double kSrgbLinearUpTo = 0.04045;
constexpr double kLinearUpTo = 0.0031308;
constexpr double kSrgbLinearSlope = 12.92;
constexpr double kSrgbOffset = 0.055;
constexpr double kSrgbGamma = 2.4;
constexpr int kLongSidePixels = 32;

struct LinearColour {
    double red = 0;
    double green = 0;
    double blue = 0;
};

struct BlurHash {
    int columns;
    int rows;
    std::vector<LinearColour> colours;
};

std::optional<int> base83(QStringView digits)
{
    int value = 0;
    for (const QChar digit : digits) {
        const qsizetype index = kDigits.indexOf(digit);
        if (index < 0)
            return std::nullopt;
        value = value * kBase + int(index);
    }
    return value;
}

double toLinear(int channel)
{
    const double encoded = double(channel) / kChannelMax;
    if (encoded <= kSrgbLinearUpTo)
        return encoded / kSrgbLinearSlope;
    return std::pow((encoded + kSrgbOffset) / (1 + kSrgbOffset), kSrgbGamma);
}

double toEncoded(double linear)
{
    const double clamped = std::clamp(linear, 0.0, 1.0);
    if (clamped <= kLinearUpTo)
        return clamped * kSrgbLinearSlope;
    return (1 + kSrgbOffset) * std::pow(clamped, 1 / kSrgbGamma) - kSrgbOffset;
}

int toSrgb(double linear)
{
    return int(std::lround(toEncoded(linear) * kChannelMax));
}

LinearColour averageColour(int packed)
{
    return {toLinear(packed >> kRedShift), toLinear((packed >> kGreenShift) & kChannelMax),
            toLinear(packed & kChannelMax)};
}

LinearColour componentColour(int packed, double maximum)
{
    const auto level = [maximum](int quantised) {
        const double centred = (quantised - kComponentLevelMiddle) / kComponentLevelMiddle;
        return std::copysign(centred * centred, centred) * maximum;
    };
    return {level(packed / (kComponentLevels * kComponentLevels)),
            level(packed / kComponentLevels % kComponentLevels), level(packed % kComponentLevels)};
}

std::optional<BlurHash> parse(QStringView hash)
{
    if (hash.size() < kHeaderDigits)
        return std::nullopt;
    const std::optional<int> sizeFlag = base83(hash.first(1));
    const std::optional<int> quantisedMaximum = base83(hash.sliced(1, 1));
    const std::optional<int> average = base83(hash.sliced(kAverageAt, kAverageDigits));
    if (!sizeFlag || !quantisedMaximum || !average)
        return std::nullopt;
    const int columns = *sizeFlag % kComponentsPerAxis + 1;
    const int rows = *sizeFlag / kComponentsPerAxis + 1;
    if (hash.size() != kHeaderDigits + kComponentDigits * (columns * rows - 1))
        return std::nullopt;
    const double maximum = (*quantisedMaximum + 1) / kMaximumSteps;
    BlurHash parsed{columns, rows, {averageColour(*average)}};
    for (qsizetype at = kHeaderDigits; at < hash.size(); at += kComponentDigits) {
        const std::optional<int> component = base83(hash.sliced(at, kComponentDigits));
        if (!component)
            return std::nullopt;
        parsed.colours.push_back(componentColour(*component, maximum));
    }
    return parsed;
}

std::vector<double> cosineTable(int pixels, int components)
{
    std::vector<double> table(std::size_t(pixels) * components);
    for (int pixel = 0; pixel < pixels; ++pixel)
        for (int component = 0; component < components; ++component)
            table[std::size_t(pixel) * components + component] =
                std::cos(std::numbers::pi * pixel * component / pixels);
    return table;
}

std::span<const double> cosinesAt(const std::vector<double> &table, int pixel, int components)
{
    return std::span<const double>(table).subspan(std::size_t(pixel) * components,
                                                  std::size_t(components));
}

QRgb pixelColour(const BlurHash &hash, std::span<const double> across,
                 std::span<const double> down)
{
    LinearColour sum;
    for (int row = 0; row < hash.rows; ++row) {
        for (int column = 0; column < hash.columns; ++column) {
            const double basis = across[column] * down[row];
            const LinearColour &colour = hash.colours[std::size_t(row) * hash.columns + column];
            sum.red += colour.red * basis;
            sum.green += colour.green * basis;
            sum.blue += colour.blue * basis;
        }
    }
    return qRgb(toSrgb(sum.red), toSrgb(sum.green), toSrgb(sum.blue));
}

QImage render(const BlurHash &hash, const QSize &size)
{
    const std::vector<double> across = cosineTable(size.width(), hash.columns);
    const std::vector<double> down = cosineTable(size.height(), hash.rows);
    QImage picture(size, QImage::Format_RGB32);
    for (int y = 0; y < size.height(); ++y) {
        auto *line = reinterpret_cast<QRgb *>(picture.scanLine(y));
        const std::span<const double> downHere = cosinesAt(down, y, hash.rows);
        for (int x = 0; x < size.width(); ++x)
            line[x] = pixelColour(hash, cosinesAt(across, x, hash.columns), downHere);
    }
    return picture;
}

QSize decodeSize(const QSize &requested)
{
    const QSize longSide(kLongSidePixels, kLongSidePixels);
    if (requested.isEmpty())
        return longSide;
    return requested.scaled(longSide, Qt::KeepAspectRatio).expandedTo(QSize(1, 1));
}

}

QImage BlurHashImageProvider::requestImage(const QString &id, QSize *size,
                                           const QSize &requestedSize)
{
    const QString hash = QUrl::fromPercentEncoding(id.toUtf8());
    const std::optional<BlurHash> parsed = parse(hash);
    const QImage picture = parsed ? render(*parsed, decodeSize(requestedSize)) : QImage();
    if (size)
        *size = picture.size();
    return picture;
}
