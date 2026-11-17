#pragma once

#include <QQuickImageProvider>

class PaletteImageProvider : public QQuickImageProvider
{
public:
    PaletteImageProvider() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
};
