#include "livepicture.h"

#include <QQuickWindow>
#include <QSGGeometryNode>
#include <QSGTexture>

#include "picturematerial.h"

LivePicture::LivePicture(QQuickItem *parent) : QQuickItem(parent) { setFlag(ItemHasContents); }

LivePicture::~LivePicture() { stopUsing(); }

void LivePicture::setCapture(LiveCapture *capture)
{
    if (capture == m_capture)
        return;
    stopUsing();
    if (m_capture)
        disconnect(m_capture, nullptr, this, nullptr);
    m_capture = capture;
    if (m_capture)
        connect(m_capture, &LiveCapture::pictureChanged, this, &LivePicture::pictureChanged);
    update();
    Q_EMIT shapeChanged();
}

void LivePicture::setKey(const QString &key)
{
    if (key == m_key)
        return;
    stopUsing();
    m_key = key;
    update();
    Q_EMIT shapeChanged();
}

template <typename T> void LivePicture::reshape(T &member, const T &value)
{
    if (member == value)
        return;
    member = value;
    update();
    Q_EMIT shapeChanged();
}

void LivePicture::setRadius(qreal radius) { reshape(m_radius, radius); }
void LivePicture::setClipRect(const QRectF &clip) { reshape(m_clip, clip); }
void LivePicture::setClipRadius(qreal radius) { reshape(m_clipRadius, radius); }
void LivePicture::setBandTop(qreal top) { reshape(m_bandTop, top); }
void LivePicture::setBandBottom(qreal bottom) { reshape(m_bandBottom, bottom); }
void LivePicture::setTint(const QColor &tint) { reshape(m_tint, tint); }

void LivePicture::geometryChange(const QRectF &now, const QRectF &before)
{
    QQuickItem::geometryChange(now, before);
    if (now.size() != before.size())
        update();
}

void LivePicture::pictureChanged(const QString &key)
{
    if (key == m_key)
        update();
}

void LivePicture::stopUsing()
{
    if (m_using && m_capture)
        m_capture->unuse(m_key, *m_using);
    m_using.reset();
}

QSGNode *LivePicture::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    QSGTexture *texture = m_capture ? m_capture->texture(m_key, window()) : nullptr;
    const std::optional<quint32> shown =
        m_capture && texture ? m_capture->shownBuffer(m_key) : std::nullopt;
    if (shown != m_using) {
        stopUsing();
        if (shown)
            m_capture->use(*shown);
        m_using = shown;
    }
    if (!texture || width() <= 0 || height() <= 0) {
        delete old;
        return nullptr;
    }
    auto *node = static_cast<QSGGeometryNode *>(old);
    if (!node) {
        node = new QSGGeometryNode;
        node->setGeometry(
            new QSGGeometry(QSGGeometry::defaultAttributes_TexturedPoint2D(), 4));
        node->setFlag(QSGNode::OwnsGeometry);
        node->setMaterial(new PictureMaterial);
        node->setFlag(QSGNode::OwnsMaterial);
    }
    const QRectF bounds(0, 0, width(), height());
    QSGGeometry::updateTexturedRectGeometry(node->geometry(), bounds, QRectF(0, 0, 1, 1));
    const double pixelRatio = window() ? window()->effectiveDevicePixelRatio() : 1.0;
    auto *material = static_cast<PictureMaterial *>(node->material());
    material->texture = texture;
    PictureShape &shape = material->shape;
    shape.size = bounds.size();
    shape.radius = m_radius;
    shape.clip = m_clip.isEmpty() ? bounds : m_clip;
    shape.clipRadius = m_clip.isEmpty() ? m_radius : m_clipRadius;
    shape.band = QPointF(m_bandTop, m_bandBottom);
    shape.tint = m_tint;
    shape.taps = PictureShape::tapsFor(texture->textureSize().width() / (width() * pixelRatio));
    shape.pixelStep = QPointF(1.0 / (width() * pixelRatio), 1.0 / (height() * pixelRatio));
    node->markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
    return node;
}
