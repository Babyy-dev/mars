#pragma once

#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QSize>
#include <memory>

class QQuickItem;
class QQuickRenderControl;
class QQuickWindow;
class QRhiRenderPassDescriptor;
class QRhiTexture;
class QRhiTextureRenderTarget;

class OffscreenScene : public QObject
{
    Q_OBJECT
public:
    enum class Press { Down, Move, Up };

    OffscreenScene(QQuickItem *content, QSize size, QObject *parent = nullptr);
    ~OffscreenScene() override;

    bool ready() const { return m_target != nullptr; }
    bool springsMoving() const;
    bool drawInto(uchar *argb32, qsizetype stride);
    void press(Press kind, QPointF at);

Q_SIGNALS:
    void changed();

private:
    bool createTarget();

    const QSize m_size;
    QPointer<QQuickItem> m_content;
    std::unique_ptr<QQuickRenderControl> m_control;
    std::unique_ptr<QQuickWindow> m_window;
    std::unique_ptr<QRhiTexture> m_texture;
    std::unique_ptr<QRhiRenderPassDescriptor> m_pass;
    std::unique_ptr<QRhiTextureRenderTarget> m_target;
};
