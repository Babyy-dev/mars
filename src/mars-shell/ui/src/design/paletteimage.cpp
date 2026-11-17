#include "paletteimage.h"

QImage PaletteImageProvider::requestImage(const QString &id, QSize *size, const QSize &)
{
    const QStringList colours = id.split(u',', Qt::SkipEmptyParts);
    QImage strip(qMax(1, int(colours.size())), 1, QImage::Format_RGBA8888);
    strip.fill(Qt::transparent);
    for (int i = 0; i < colours.size(); ++i) {
        bool ok = false;
        const uint rgb = colours[i].toUInt(&ok, 16);
        if (ok)
            strip.setPixel(i, 0, qRgb(qRed(rgb), qGreen(rgb), qBlue(rgb)));
    }
    if (size)
        *size = strip.size();
    return strip;
}
