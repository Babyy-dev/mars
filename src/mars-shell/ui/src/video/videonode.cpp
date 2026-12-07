#include "videonode.h"

#include <QImage>
#include <QQuickWindow>
#include <fcntl.h>
#include <sys/stat.h>
#include <utility>

#include <gst/allocators/gstdmabuf.h>
#include <gst/video/video.h>

#include "picturematerial.h"

namespace {

constexpr qsizetype kMostPooledFrames = 24;

void unref(GstSample *&sample)
{
    if (sample)
        gst_sample_unref(std::exchange(sample, nullptr));
}

bool carriesDmabuf(GstSample *sample)
{
    const GstCapsFeatures *features = gst_caps_get_features(gst_sample_get_caps(sample), 0);
    return features && gst_caps_features_contains(features, GST_CAPS_FEATURE_MEMORY_DMABUF);
}

bool describe(GstSample *sample, int fd, DmabufPlanes &planes)
{
    GstVideoInfoDmaDrm drm;
    if (!gst_video_info_dma_drm_from_caps(&drm, gst_sample_get_caps(sample)))
        return false;
    const GstVideoMeta *meta = gst_buffer_get_video_meta(gst_sample_get_buffer(sample));
    if (!meta)
        return false;
    planes.width = quint32(GST_VIDEO_INFO_WIDTH(&drm.vinfo));
    planes.height = quint32(GST_VIDEO_INFO_HEIGHT(&drm.vinfo));
    planes.fourcc = drm.drm_fourcc;
    planes.modifier = drm.drm_modifier;
    planes.count = int(meta->n_planes);
    for (guint i = 0; i < meta->n_planes; ++i) {
        planes.fds[i] = ::fcntl(fd, F_DUPFD_CLOEXEC, 0);
        planes.offsets[i] = quint32(meta->offset[i]);
        planes.strides[i] = quint32(meta->stride[i]);
    }
    return true;
}

}

VideoNode::VideoNode()
{
    setGeometry(new QSGGeometry(QSGGeometry::defaultAttributes_TexturedPoint2D(), 4));
    setFlag(OwnsGeometry);
    setMaterial(new PictureMaterial);
    setFlag(OwnsMaterial);
}

VideoNode::~VideoNode() { letGo(); }

PictureMaterial *VideoNode::picture() const { return static_cast<PictureMaterial *>(material()); }

void VideoNode::follow(quint64 generation)
{
    if (generation == m_generation)
        return;
    letGo();
    m_generation = generation;
}

void VideoNode::show(GstSample *sample, QQuickWindow *window)
{
    QSGTexture *texture = carriesDmabuf(sample) ? textureForDmabuf(sample, window)
                                                : textureForImage(sample, window);
    if (!texture) {
        gst_sample_unref(sample);
        return;
    }
    m_texture = texture;
    unref(m_before);
    m_before = std::exchange(m_shown, sample);
}

QSGTexture *VideoNode::textureForDmabuf(GstSample *sample, QQuickWindow *window)
{
    GstMemory *memory = gst_buffer_peek_memory(gst_sample_get_buffer(sample), 0);
    const int fd = gst_dmabuf_memory_get_fd(memory);
    struct stat about{};
    if (fd < 0 || ::fstat(fd, &about) != 0)
        return nullptr;
    const auto id = quint32(about.st_ino);
    if (m_imported.contains(id))
        return m_textures.forBuffer(id, DmabufPlanes{}, window);
    if (m_imported.size() >= kMostPooledFrames) {
        m_texture = nullptr;
        m_textures.clear();
        m_imported.clear();
    }
    DmabufPlanes planes;
    if (!describe(sample, fd, planes))
        return nullptr;
    QSGTexture *texture = m_textures.forBuffer(id, planes, window);
    if (texture)
        m_imported.insert(id);
    return texture;
}

QSGTexture *VideoNode::textureForImage(GstSample *sample, QQuickWindow *window)
{
    GstVideoInfo info;
    if (!gst_video_info_from_caps(&info, gst_sample_get_caps(sample)))
        return nullptr;
    GstMapInfo map{};
    if (!gst_buffer_map(gst_sample_get_buffer(sample), &map, GST_MAP_READ))
        return nullptr;
    const QImage image(map.data, GST_VIDEO_INFO_WIDTH(&info), GST_VIDEO_INFO_HEIGHT(&info),
                       GST_VIDEO_INFO_PLANE_STRIDE(&info, 0), QImage::Format_RGBX8888);
    QSGTexture *texture = m_textures.forImage(image, window);
    unmap();
    m_mapped = gst_sample_ref(sample);
    m_map = map;
    return texture;
}

void VideoNode::unmap()
{
    if (!m_mapped)
        return;
    gst_buffer_unmap(gst_sample_get_buffer(m_mapped), &m_map);
    unref(m_mapped);
}

void VideoNode::letGo()
{
    m_texture = nullptr;
    m_textures.clear();
    m_imported.clear();
    unmap();
    unref(m_shown);
    unref(m_before);
}
