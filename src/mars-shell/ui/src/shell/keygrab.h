#pragma once

#include <QPointer>
#include <QQuickItem>
#include <QtQml/qqmlregistration.h>

class QQuickWindow;

class KeyGrab : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
public:
    explicit KeyGrab(QQuickItem *parent = nullptr);
    ~KeyGrab() override;
    bool active() const { return m_active; }
    void setActive(bool active);

Q_SIGNALS:
    void activeChanged();

private:
    void holdWhereWanted();

    QPointer<QQuickWindow> m_heldWindow;
    bool m_active = false;
};
