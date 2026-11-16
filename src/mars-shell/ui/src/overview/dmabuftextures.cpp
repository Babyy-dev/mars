#include "dmabuftextures.h"

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <QOpenGLContext>
#include <QOpenGLFunctions>
#include <QQuickWindow>
#include <QSGTexture>
#include <QtQuick/qsgtexture_platform.h>
#include <array>
#include <cstdio>
#include <vector>

namespace {

using CreateImage = PFNEGLCREATEIMAGEKHRPROC;
using DestroyImage = PFNEGLDESTROYIMAGEKHRPROC;
using ImageTargetTexture = void (*)(unsigned int target, void *image);

struct EglCalls {
    CreateImage create = nullptr;
    DestroyImage destroy = nullptr;
    ImageTargetTexture bind = nullptr;
};

const EglCalls &eglCalls()
{
    static const EglCalls calls{
        reinterpret_cast<CreateImage>(eglGetProcAddress("eglCreateImageKHR")),
        reinterpret_cast<DestroyImage>(eglGetProcAddress("eglDestroyImageKHR")),
        reinterpret_cast<ImageTargetTexture>(eglGetProcAddress("glEGLImageTargetTexture2DOES")),
    };
    return calls;
}

constexpr std::array<std::array<EGLint, 5>, 4> kPlaneAttributes{{
    {EGL_DMA_BUF_PLANE0_FD_EXT, EGL_DMA_BUF_PLANE0_OFFSET_EXT, EGL_DMA_BUF_PLANE0_PITCH_EXT,
     EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT},
    {EGL_DMA_BUF_PLANE1_FD_EXT, EGL_DMA_BUF_PLANE1_OFFSET_EXT, EGL_DMA_BUF_PLANE1_PITCH_EXT,
     EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT},
    {EGL_DMA_BUF_PLANE2_FD_EXT, EGL_DMA_BUF_PLANE2_OFFSET_EXT, EGL_DMA_BUF_PLANE2_PITCH_EXT,
     EGL_DMA_BUF_PLANE2_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE2_MODIFIER_HI_EXT},
    {EGL_DMA_BUF_PLANE3_FD_EXT, EGL_DMA_BUF_PLANE3_OFFSET_EXT, EGL_DMA_BUF_PLANE3_PITCH_EXT,
     EGL_DMA_BUF_PLANE3_MODIFIER_LO_EXT, EGL_DMA_BUF_PLANE3_MODIFIER_HI_EXT},
}};

std::vector<EGLint> imageAttributes(const DmabufPlanes &planes)
{
    std::vector<EGLint> attributes{EGL_WIDTH, EGLint(planes.width), EGL_HEIGHT,
                                   EGLint(planes.height), EGL_LINUX_DRM_FOURCC_EXT,
                                   EGLint(planes.fourcc)};
    for (int i = 0; i < planes.count; ++i) {
        const auto &names = kPlaneAttributes[size_t(i)];
        attributes.insert(attributes.end(),
                          {names[0], planes.fds[size_t(i)], names[1],
                           EGLint(planes.offsets[size_t(i)]), names[2],
                           EGLint(planes.strides[size_t(i)]), names[3],
                           EGLint(planes.modifier & 0xffffffff), names[4],
                           EGLint(planes.modifier >> 32)});
    }
    attributes.push_back(EGL_NONE);
    return attributes;
}

}

DmabufTextures::~DmabufTextures() { clear(); }

QSGTexture *DmabufTextures::forBuffer(quint32 id, const DmabufPlanes &planes, QQuickWindow *window)
{
    if (const auto found = m_buffers.find(id); found != m_buffers.end())
        return found->second.texture.get();
    QOpenGLContext *context = QOpenGLContext::currentContext();
    const EglCalls &egl = eglCalls();
    if (!context || !egl.create || !egl.bind)
        return nullptr;
    m_eglDisplay = eglGetCurrentDisplay();
    const std::vector<EGLint> attributes = imageAttributes(planes);
    EGLImageKHR image = egl.create(m_eglDisplay, EGL_NO_CONTEXT, EGL_LINUX_DMA_BUF_EXT, nullptr,
                                   attributes.data());
    if (image == EGL_NO_IMAGE_KHR) {
        std::fprintf(stderr, "mars-ui: capture: the GPU can't show a captured buffer (%#x)\n",
                     eglGetError());
        return nullptr;
    }
    QOpenGLFunctions *gl = context->functions();
    GLuint name = 0;
    gl->glGenTextures(1, &name);
    gl->glBindTexture(GL_TEXTURE_2D, name);
    gl->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    gl->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    egl.bind(GL_TEXTURE_2D, image);
    gl->glBindTexture(GL_TEXTURE_2D, 0);
    Imported imported;
    imported.glTexture = name;
    imported.eglImage = image;
    imported.texture.reset(QNativeInterface::QSGOpenGLTexture::fromNative(
        name, window, QSize(int(planes.width), int(planes.height)),
        QQuickWindow::TextureHasAlphaChannel));
    imported.texture->setFiltering(QSGTexture::Linear);
    QSGTexture *texture = imported.texture.get();
    m_buffers.emplace(id, std::move(imported));
    return texture;
}

QSGTexture *DmabufTextures::forImage(const QImage &image, QQuickWindow *window)
{
    if (!m_image || m_imageKey != image.cacheKey()) {
        m_image.reset(window->createTextureFromImage(image));
        m_imageKey = image.cacheKey();
        if (m_image)
            m_image->setFiltering(QSGTexture::Linear);
    }
    return m_image.get();
}

void DmabufTextures::forget(quint32 id)
{
    auto found = m_buffers.find(id);
    if (found == m_buffers.end())
        return;
    destroy(found->second);
    m_buffers.erase(found);
}

void DmabufTextures::clear()
{
    for (auto &[id, imported] : m_buffers)
        destroy(imported);
    m_buffers.clear();
    m_image.reset();
}

void DmabufTextures::destroy(Imported &imported)
{
    imported.texture.reset();
    if (QOpenGLContext *context = QOpenGLContext::currentContext())
        context->functions()->glDeleteTextures(1, &imported.glTexture);
    if (imported.eglImage && eglCalls().destroy)
        eglCalls().destroy(m_eglDisplay, imported.eglImage);
}
