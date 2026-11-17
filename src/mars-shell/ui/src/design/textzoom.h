#pragma once

#include <QObject>
#include <QPointer>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml/qqmlregistration.h>

class WindowTextZoom : public QObject
{
    Q_OBJECT
public:
    static WindowTextZoom *of(QQuickWindow *window);
    qreal factor() const { return m_factor; }
    void setFactor(qreal factor);

Q_SIGNALS:
    void factorChanged();

private:
    explicit WindowTextZoom(QQuickWindow *window);

    qreal m_factor = 1;
};

class TextZoomAttached : public QObject
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(qreal factor READ factor WRITE setFactor NOTIFY factorChanged)
public:
    explicit TextZoomAttached(QObject *owner);
    qreal factor() const;
    void setFactor(qreal factor);

Q_SIGNALS:
    void factorChanged();

private:
    void follow(QQuickWindow *window);

    QPointer<WindowTextZoom> m_zoom;
    QMetaObject::Connection m_followed;
};

class TextZoom : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("TextZoom is an attached property")
    QML_ATTACHED(TextZoomAttached)
public:
    static TextZoomAttached *qmlAttachedProperties(QObject *owner);
};
