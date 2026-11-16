#pragma once

#include <QColor>
#include <QPointer>
#include <QQuickItem>
#include <QRectF>
#include <QtQml/qqmlregistration.h>
#include <optional>

#include "livecapture.h"

class LivePicture : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(LiveCapture *capture READ capture WRITE setCapture NOTIFY shapeChanged)
    Q_PROPERTY(QString key READ key WRITE setKey NOTIFY shapeChanged)
    Q_PROPERTY(qreal radius MEMBER m_radius WRITE setRadius NOTIFY shapeChanged)
    Q_PROPERTY(QRectF clipRect MEMBER m_clip WRITE setClipRect NOTIFY shapeChanged)
    Q_PROPERTY(qreal clipRadius MEMBER m_clipRadius WRITE setClipRadius NOTIFY shapeChanged)
    Q_PROPERTY(qreal bandTop MEMBER m_bandTop WRITE setBandTop NOTIFY shapeChanged)
    Q_PROPERTY(qreal bandBottom MEMBER m_bandBottom WRITE setBandBottom NOTIFY shapeChanged)
    Q_PROPERTY(QColor tint MEMBER m_tint WRITE setTint NOTIFY shapeChanged)
public:
    explicit LivePicture(QQuickItem *parent = nullptr);
    ~LivePicture() override;

    LiveCapture *capture() const { return m_capture; }
    void setCapture(LiveCapture *capture);
    QString key() const { return m_key; }
    void setKey(const QString &key);
    void setRadius(qreal radius);
    void setClipRect(const QRectF &clip);
    void setClipRadius(qreal radius);
    void setBandTop(qreal top);
    void setBandBottom(qreal bottom);
    void setTint(const QColor &tint);

Q_SIGNALS:
    void shapeChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
    void geometryChange(const QRectF &now, const QRectF &before) override;

private:
    void pictureChanged(const QString &key);
    void stopUsing();
    template <typename T> void reshape(T &member, const T &value);

    QPointer<LiveCapture> m_capture;
    QString m_key;
    qreal m_radius = 0;
    QRectF m_clip;
    qreal m_clipRadius = 0;
    qreal m_bandTop = -1e9;
    qreal m_bandBottom = 1e9;
    QColor m_tint = Qt::transparent;
    std::optional<quint32> m_using;
};
