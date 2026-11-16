#pragma once

#include <QSGGeometryNode>
#include <QSet>

#include <gst/gst.h>

#include "dmabuftextures.h"

class QQuickWindow;
class PictureMaterial;

class VideoNode : public QSGGeometryNode
{
public:
    VideoNode();
    ~VideoNode() override;
    VideoNode(const VideoNode &) = delete;
    VideoNode &operator=(const VideoNode &) = delete;

    void follow(quint64 generation);
    void show(GstSample *sample, QQuickWindow *window);
    QSGTexture *texture() const { return m_texture; }
    PictureMaterial *picture() const;

private:
    QSGTexture *textureForDmabuf(GstSample *sample, QQuickWindow *window);
    QSGTexture *textureForImage(GstSample *sample, QQuickWindow *window);
    void unmap();
    void letGo();

    DmabufTextures m_textures;
    QSet<quint32> m_imported;
    GstSample *m_mapped = nullptr;
    GstMapInfo m_map{};
    GstSample *m_shown = nullptr;
    GstSample *m_before = nullptr;
    QSGTexture *m_texture = nullptr;
    quint64 m_generation = 0;
};
