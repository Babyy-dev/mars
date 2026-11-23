#pragma once

#include <QPointF>
#include <QPointer>
#include <QQuickItem>
#include <QQuickTransform>
#include <QtQml/qqmlregistration.h>

class PixelOffset : public QQuickTransform
{
    Q_OBJECT
public:
    using QQuickTransform::QQuickTransform;
    void applyTo(QMatrix4x4 *matrix) const override;
    void setOffset(QPointF offset);

private:
    QPointF m_offset;
};

class PixelSnap : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("PixelSnap is an attached property")
    QML_ATTACHED(PixelSnap)
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
public:
    explicit PixelSnap(QQuickItem *item);
    static PixelSnap *qmlAttachedProperties(QObject *object);

    bool active() const { return m_active; }
    void setActive(bool active);

Q_SIGNALS:
    void activeChanged();

private:
    void follow();
    void place();

    QQuickItem *m_item;
    PixelOffset *m_offset;
    QPointer<QQuickWindow> m_window;
    bool m_active = false;
    bool m_offsetApplied = false;
};
