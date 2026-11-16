#pragma once

#include <QPointer>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRect>
#include <QtQml/qqmlregistration.h>

class TipWindow : public QQuickWindow
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QRect anchorRect READ anchorRect WRITE setAnchorRect NOTIFY placementChanged)
    Q_PROPERTY(int shift READ shift WRITE setShift NOTIFY placementChanged)
    Q_PROPERTY(QQuickItem *owner READ owner WRITE setOwner NOTIFY ownerChanged)
    Q_PROPERTY(bool ownerShown READ ownerShown NOTIFY ownerShownChanged)
    Q_PROPERTY(bool shown READ shown WRITE setShown NOTIFY shownChanged)
public:
    explicit TipWindow(QWindow *parent = nullptr);

    QRect anchorRect() const { return m_anchorRect; }
    int shift() const { return m_shift; }
    void setAnchorRect(const QRect &rect);
    void setShift(int shift);
    QQuickItem *owner() const { return m_owner; }
    void setOwner(QQuickItem *owner);
    bool ownerShown() const { return m_ownerShown; }
    bool shown() const { return m_shown; }
    void setShown(bool shown);

Q_SIGNALS:
    void placementChanged();
    void ownerChanged();
    void ownerShownChanged();
    void shownChanged();

private:
    void place();
    void followOwnerWindow();
    void updateOwnerShown();

    QRect m_anchorRect;
    int m_shift = 0;
    QPointer<QQuickItem> m_owner;
    QPointer<QQuickWindow> m_ownerWindow;
    bool m_ownerShown = false;
    bool m_shown = false;
};
