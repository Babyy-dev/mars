#include "tipwindow.h"

#include <QPoint>

namespace {

constexpr uint kSlideX = 1;
constexpr uint kFlipY = 8;

}

TipWindow::TipWindow(QWindow *parent) : QQuickWindow(parent)
{
    setFlags(Qt::ToolTip | Qt::FramelessWindowHint | Qt::WindowTransparentForInput |
             Qt::WindowDoesNotAcceptFocus);
    setColor(Qt::transparent);
    setPersistentGraphics(false);
    setPersistentSceneGraph(false);
    setProperty("_q_waylandPopupAnchor", QVariant::fromValue(Qt::Edges(Qt::BottomEdge)));
    setProperty("_q_waylandPopupGravity", QVariant::fromValue(Qt::Edges(Qt::BottomEdge)));
    setProperty("_q_waylandPopupConstraintAdjustment", kSlideX | kFlipY);
    place();
}

void TipWindow::setShown(bool shown)
{
    if (shown == m_shown)
        return;
    m_shown = shown;
    if (shown)
        show();
    else
        destroy();
    Q_EMIT shownChanged();
}

void TipWindow::setAnchorRect(const QRect &rect)
{
    if (rect == m_anchorRect)
        return;
    m_anchorRect = rect;
    place();
    Q_EMIT placementChanged();
}

void TipWindow::setShift(int shift)
{
    if (shift == m_shift)
        return;
    m_shift = shift;
    place();
    Q_EMIT placementChanged();
}

void TipWindow::place()
{
    setProperty("_q_waylandPopupAnchorRect", m_anchorRect);
    setProperty("_q_waylandPopupOffset", QPoint(m_shift, 0));
}

void TipWindow::setOwner(QQuickItem *owner)
{
    if (owner == m_owner)
        return;
    if (m_owner)
        disconnect(m_owner, nullptr, this, nullptr);
    m_owner = owner;
    if (owner)
        connect(owner, &QQuickItem::windowChanged, this, &TipWindow::followOwnerWindow);
    followOwnerWindow();
    Q_EMIT ownerChanged();
}

void TipWindow::followOwnerWindow()
{
    QQuickWindow *window = m_owner ? m_owner->window() : nullptr;
    if (window != m_ownerWindow) {
        if (m_ownerWindow)
            disconnect(m_ownerWindow, nullptr, this, nullptr);
        m_ownerWindow = window;
        if (window)
            connect(window, &QWindow::visibleChanged, this, &TipWindow::updateOwnerShown);
        if (window)
            setTransientParent(window);
    }
    updateOwnerShown();
}

void TipWindow::updateOwnerShown()
{
    const bool shown = m_ownerWindow && m_ownerWindow->isVisible();
    if (shown == m_ownerShown)
        return;
    m_ownerShown = shown;
    Q_EMIT ownerShownChanged();
}
