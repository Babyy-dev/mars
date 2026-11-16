#pragma once

#include <QImage>
#include <QSGTexture>
#include <memory>
#include <unordered_map>

#include "dmabufplanes.h"

class QQuickWindow;

class DmabufTextures
{
public:
    DmabufTextures() = default;
    ~DmabufTextures();
    DmabufTextures(const DmabufTextures &) = delete;
    DmabufTextures &operator=(const DmabufTextures &) = delete;

    QSGTexture *forBuffer(quint32 id, const DmabufPlanes &planes, QQuickWindow *window);
    QSGTexture *forImage(const QImage &image, QQuickWindow *window);
    void forget(quint32 id);
    void clear();

private:
    struct Imported {
        std::unique_ptr<QSGTexture> texture;
        unsigned int glTexture = 0;
        void *eglImage = nullptr;
    };

    void destroy(Imported &imported);

    std::unordered_map<quint32, Imported> m_buffers;
    std::unique_ptr<QSGTexture> m_image;
    qint64 m_imageKey = 0;
    void *m_eglDisplay = nullptr;
};
