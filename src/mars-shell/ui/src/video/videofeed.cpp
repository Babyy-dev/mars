#include "videofeed.h"

#include <QQuickWindow>
#include <QSGTexture>
#include <algorithm>
#include <array>

#include "picturematerial.h"
#include "videonode.h"

namespace {

constexpr std::array kTurns{VideoStream::Direction::Upright, VideoStream::Direction::TurnedLeft,
                            VideoStream::Direction::UpsideDown,
                            VideoStream::Direction::TurnedRight};
constexpr qreal kEverywhere = 1e9;

QRectF placed(const QSizeF &frame, const QSizeF &room, bool fill)
{
    const qreal across = room.width() / frame.width();
    const qreal down = room.height() / frame.height();
    const qreal scale = fill ? std::max(across, down) : std::min(across, down);
    const QSizeF size = frame * scale;
    return QRectF(QPointF((room.width() - size.width()) / 2, (room.height() - size.height()) / 2),
                  size);
}

}

VideoFeed::VideoFeed(QQuickItem *parent) : QQuickItem(parent)
{
    setFlag(ItemHasContents);
    connect(&m_stream, &VideoStream::frameArrived, this, &VideoFeed::frameArrived);
}

void VideoFeed::setSource(const QString &source)
{
    if (source == m_source)
        return;
    m_source = source;
    playOrStop();
    Q_EMIT sourceChanged();
}

void VideoFeed::setPaused(bool paused)
{
    if (paused == m_paused)
        return;
    m_paused = paused;
    m_stream.setPaused(m_paused);
    Q_EMIT pausedChanged();
}

void VideoFeed::setTurn(int turn)
{
    if (turn == m_turn)
        return;
    m_turn = turn;
    m_stream.setDirection(direction());
    Q_EMIT directionChanged();
}

void VideoFeed::setMirror(bool mirror)
{
    if (mirror == m_mirror)
        return;
    m_mirror = mirror;
    m_stream.setDirection(direction());
    Q_EMIT directionChanged();
}

void VideoFeed::setFill(bool fill)
{
    if (fill == m_fill)
        return;
    m_fill = fill;
    update();
    Q_EMIT shapeChanged();
}

void VideoFeed::setSplit(qreal split)
{
    if (split == m_split)
        return;
    m_split = split;
    update();
    Q_EMIT splitChanged();
}

void VideoFeed::setRadius(qreal radius)
{
    if (radius == m_radius)
        return;
    m_radius = radius;
    update();
    Q_EMIT shapeChanged();
}

VideoStream::Direction VideoFeed::direction() const
{
    if (m_mirror)
        return VideoStream::Direction::Mirrored;
    return kTurns[size_t(((m_turn % 4) + 4) % 4)];
}

void VideoFeed::playOrStop()
{
    if (isVisible() && window() && window()->isVisible() && !m_source.isEmpty()) {
        m_stream.setDirection(direction());
        m_stream.setPaused(m_paused);
        m_stream.play(m_source);
        return;
    }
    m_stream.stop();
    setShowing(false);
}

void VideoFeed::itemChange(ItemChange change, const ItemChangeData &value)
{
    QQuickItem::itemChange(change, value);
    if (change == ItemSceneChange)
        followWindow(value.window);
    if (change == ItemVisibleHasChanged || change == ItemSceneChange)
        playOrStop();
}

void VideoFeed::followWindow(QQuickWindow *window)
{
    disconnect(m_windowShown);
    if (window)
        m_windowShown = connect(window, &QWindow::visibleChanged, this, &VideoFeed::playOrStop);
}

void VideoFeed::geometryChange(const QRectF &now, const QRectF &before)
{
    QQuickItem::geometryChange(now, before);
    if (now.size() != before.size())
        update();
}

void VideoFeed::frameArrived(QSize size)
{
    if (m_source.isEmpty())
        return;
    if (stacked())
        size.setHeight(size.height() / 2);
    if (size != m_frameSize) {
        m_frameSize = size;
        Q_EMIT frameSizeChanged();
    }
    setShowing(true);
    update();
}

void VideoFeed::setShowing(bool showing)
{
    if (showing == m_showing)
        return;
    m_showing = showing;
    update();
    Q_EMIT showingChanged();
}

qreal VideoFeed::splitWithin(const QRectF &picture) const
{
    if (!stacked())
        return -1;
    if (m_split < 0)
        return 0;
    return std::clamp((m_split * width() - picture.x()) / picture.width(), 0.0, 1.0);
}

QSGNode *VideoFeed::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    auto *node = static_cast<VideoNode *>(old);
    if (!m_showing || width() <= 0 || height() <= 0) {
        delete node;
        return nullptr;
    }
    if (!node)
        node = new VideoNode;
    node->follow(m_stream.generation());
    if (GstSample *sample = m_stream.takeNewest())
        node->show(sample, window());
    QSGTexture *texture = node->texture();
    if (!texture) {
        delete node;
        return nullptr;
    }
    const QSizeF textureSize = texture->textureSize();
    const QSizeF frame(textureSize.width(),
                       stacked() ? textureSize.height() / 2 : textureSize.height());
    const QRectF picture = placed(frame, size(), m_fill);
    QSGGeometry::updateTexturedRectGeometry(node->geometry(), picture, QRectF(0, 0, 1, 1));
    const qreal pixelRatio = window()->effectiveDevicePixelRatio();
    PictureMaterial *material = node->picture();
    material->texture = texture;
    PictureShape &shape = material->shape;
    shape.size = picture.size();
    shape.radius = m_fill ? 0 : m_radius;
    shape.clip = m_fill ? QRectF(-picture.topLeft(), size()) : QRectF(QPointF(), picture.size());
    shape.clipRadius = m_radius;
    shape.band = QPointF(-kEverywhere, kEverywhere);
    shape.tint = Qt::transparent;
    shape.split = splitWithin(picture);
    const QSizeF drawnPixels = picture.size() * pixelRatio;
    shape.taps = PictureShape::tapsFor(textureSize.width() / drawnPixels.width());
    shape.pixelStep = QPointF(1.0 / drawnPixels.width(), 1.0 / drawnPixels.height());
    node->markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
    return node;
}
