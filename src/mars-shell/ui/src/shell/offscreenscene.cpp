#include "offscreenscene.h"

#include <QCoreApplication>
#include <QMouseEvent>
#include <QPointingDevice>
#include <QQuickItem>
#include <QQuickRenderControl>
#include <QQuickRenderTarget>
#include <QQuickWindow>
#include <cstring>
#include <rhi/qrhi.h>

#include "spring.h"

namespace {

constexpr int kBytesPerPixel = 4;

void copyAsArgb32(const QByteArray &rgba, QSize size, bool upsideDown, uchar *argb32,
                  qsizetype stride)
{
    const qsizetype rowBytes = qsizetype(size.width()) * kBytesPerPixel;
    for (int row = 0; row < size.height(); ++row) {
        const int fromRow = upsideDown ? size.height() - 1 - row : row;
        const auto *from = reinterpret_cast<const uchar *>(rgba.constData()) + fromRow * rowBytes;
        uchar *to = argb32 + row * stride;
        for (qsizetype x = 0; x < rowBytes; x += kBytesPerPixel) {
            to[x] = from[x + 2];
            to[x + 1] = from[x + 1];
            to[x + 2] = from[x];
            to[x + 3] = from[x + 3];
        }
    }
}

}

OffscreenScene::OffscreenScene(QQuickItem *content, QSize size, QObject *parent)
    : QObject(parent)
    , m_size(size)
    , m_content(content)
    , m_control(std::make_unique<QQuickRenderControl>())
    , m_window(std::make_unique<QQuickWindow>(m_control.get()))
{
    m_window->setProperty(FrameClock::kDrawnOffscreen, true);
    m_window->setColor(Qt::transparent);
    m_window->setGeometry(0, 0, size.width(), size.height());
    m_window->contentItem()->setSize(size);
    if (m_content) {
        m_content->setParentItem(m_window->contentItem());
        m_content->setSize(size);
    }
    connect(m_control.get(), &QQuickRenderControl::renderRequested, this,
            &OffscreenScene::changed);
    connect(m_control.get(), &QQuickRenderControl::sceneChanged, this, &OffscreenScene::changed);
    if (!m_control->initialize() || !createTarget()) {
        qWarning("lock canvas: no offscreen renderer, so no Now Bar");
        m_target.reset();
    }
}

OffscreenScene::~OffscreenScene()
{
    if (m_content)
        m_content->setParentItem(nullptr);
    m_target.reset();
    m_pass.reset();
    m_texture.reset();
    m_window.reset();
    m_control.reset();
}

bool OffscreenScene::createTarget()
{
    QRhi *rhi = m_control->rhi();
    if (!rhi)
        return false;
    m_texture.reset(rhi->newTexture(QRhiTexture::RGBA8, m_size, 1,
                                    QRhiTexture::RenderTarget
                                        | QRhiTexture::UsedAsTransferSource));
    if (!m_texture->create())
        return false;
    m_target.reset(rhi->newTextureRenderTarget({m_texture.get()}));
    m_pass.reset(m_target->newCompatibleRenderPassDescriptor());
    m_target->setRenderPassDescriptor(m_pass.get());
    if (!m_target->create())
        return false;
    m_window->setRenderTarget(QQuickRenderTarget::fromRhiRenderTarget(m_target.get()));
    return true;
}

bool OffscreenScene::springsMoving() const
{
    return FrameClock::springsMoving(m_window.get());
}

bool OffscreenScene::drawInto(uchar *argb32, qsizetype stride)
{
    if (!ready())
        return false;
    m_control->polishItems();
    m_control->beginFrame();
    m_control->sync();
    m_control->render();
    QRhi *rhi = m_control->rhi();
    QRhiReadbackResult pixels;
    QRhiResourceUpdateBatch *readback = rhi->nextResourceUpdateBatch();
    readback->readBackTexture(QRhiReadbackDescription(m_texture.get()), &pixels);
    m_control->commandBuffer()->resourceUpdate(readback);
    m_control->endFrame();
    if (pixels.data.size() < qsizetype(m_size.width()) * m_size.height() * kBytesPerPixel)
        return false;
    copyAsArgb32(pixels.data, m_size, rhi->isYUpInFramebuffer(), argb32, stride);
    return true;
}

void OffscreenScene::press(Press kind, QPointF at)
{
    const QEvent::Type type = kind == Press::Down ? QEvent::MouseButtonPress
                              : kind == Press::Up ? QEvent::MouseButtonRelease
                                                  : QEvent::MouseMove;
    const Qt::MouseButtons held = kind == Press::Up ? Qt::NoButton : Qt::LeftButton;
    const Qt::MouseButton button = kind == Press::Move ? Qt::NoButton : Qt::LeftButton;
    QMouseEvent event(type, at, at, at, button, held, Qt::NoModifier,
                      QPointingDevice::primaryPointingDevice());
    QCoreApplication::sendEvent(m_window.get(), &event);
}
