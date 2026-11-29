#pragma once

#include <QQuickImageProvider>

class BlurHashImageProvider : public QQuickImageProvider
{
public:
    BlurHashImageProvider() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
};
