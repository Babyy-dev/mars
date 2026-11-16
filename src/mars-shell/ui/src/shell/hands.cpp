#include "hands.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QEventLoop>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMetaEnum>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTextCharFormat>
#include <QTimer>
#include <cmath>
#include <qpa/qwindowsysteminterface.h>

#include "shell.h"

using namespace Qt::StringLiterals;
using Delivery = QWindowSystemInterface::SynchronousDelivery;

namespace {

constexpr int kWheelUnitsPerNotch = 120;
constexpr int kAngleUnitsPerPixel = 8;
constexpr int kPinchFingers = 2;

bool allowed(QQuickItem *target)
{
    if (!Shell::instance()->dev()) {
        Shell::instance()->log(u"Hands: dev profile only"_s);
        return false;
    }
    return target != nullptr;
}

bool allowedWithWindow(QQuickItem *item)
{
    return allowed(item) && item->window();
}

Qt::KeyboardModifiers modifiersNamed(const QString &names)
{
    Qt::KeyboardModifiers modifiers;
    for (const QString &name : names.split(u'+', Qt::SkipEmptyParts)) {
        if (name == u"ctrl")
            modifiers |= Qt::ControlModifier;
        else if (name == u"shift")
            modifiers |= Qt::ShiftModifier;
        else if (name == u"alt")
            modifiers |= Qt::AltModifier;
    }
    return modifiers;
}

void sendKey(QQuickItem *target, int key, Qt::KeyboardModifiers modifiers, const QString &text)
{
    QKeyEvent press(QEvent::KeyPress, key, modifiers, text);
    QCoreApplication::sendEvent(target, &press);
    QKeyEvent release(QEvent::KeyRelease, key, modifiers, text);
    QCoreApplication::sendEvent(target, &release);
}

QString textOfKey(int key, const QString &name, Qt::KeyboardModifiers modifiers)
{
    if (key == Qt::Key_Return || key == Qt::Key_Enter)
        return u"\r"_s;
    if (key == Qt::Key_Backspace)
        return u"\b"_s;
    if (key == Qt::Key_Escape)
        return u"\x1b"_s;
    if (name.size() == 1 && !(modifiers & Qt::ControlModifier))
        return (modifiers & Qt::ShiftModifier) ? name.toUpper() : name.toLower();
    return {};
}

void mouse(QQuickWindow *window, QPointF at, Qt::MouseButtons buttons, Qt::MouseButton button,
           QEvent::Type type, Qt::KeyboardModifiers modifiers = Qt::NoModifier)
{
    QWindowSystemInterface::handleMouseEvent<Delivery>(window, at, window->mapToGlobal(at),
                                                       buttons, button, type, modifiers);
}

Qt::MouseButton buttonNamed(const QString &name)
{
    if (name == u"right")
        return Qt::RightButton;
    if (name == u"middle")
        return Qt::MiddleButton;
    return Qt::LeftButton;
}

void waitWithEventsRunning(int ms)
{
    QEventLoop loop;
    QTimer::singleShot(ms, &loop, &QEventLoop::quit);
    loop.exec();
}

ulong eventTime()
{
    return ulong(QDateTime::currentMSecsSinceEpoch());
}

void touchpadScroll(QQuickWindow *window, QPointF at, QPoint pixels, Qt::ScrollPhase phase)
{
    QWindowSystemInterface::handleWheelEvent(window, at, window->mapToGlobal(at), pixels,
                                             pixels * kAngleUnitsPerPixel, Qt::NoModifier, phase,
                                             Qt::MouseEventSynthesizedBySystem);
    QWindowSystemInterface::flushWindowSystemEvents();
}

void touchpadPinch(QQuickWindow *window, QPointF at, Qt::NativeGestureType type, double scaleStep)
{
    const QPointingDevice *device = QPointingDevice::primaryPointingDevice();
    if (type == Qt::ZoomNativeGesture)
        QWindowSystemInterface::handleGestureEventWithRealValue(
                window, eventTime(), device, type, scaleStep, at, window->mapToGlobal(at),
                kPinchFingers);
    else
        QWindowSystemInterface::handleGestureEvent(window, eventTime(), device, type, at,
                                                   window->mapToGlobal(at), kPinchFingers);
    QWindowSystemInterface::flushWindowSystemEvents();
}

}

bool Hands::type(QQuickItem *target, const QString &text)
{
    if (!allowed(target))
        return false;
    for (const QChar c : text) {
        const QKeySequence sequence{QString(c)};
        int key = sequence.count() ? sequence[0].key() : 0;
        if (c == u' ')
            key = Qt::Key_Space;
        sendKey(target, key ? key : Qt::Key_unknown,
                c.isUpper() ? Qt::ShiftModifier : Qt::NoModifier, QString(c));
    }
    return true;
}

bool Hands::key(QQuickItem *target, const QString &name, const QString &modifiers)
{
    if (!allowed(target))
        return false;
    bool known = false;
    const int key = QMetaEnum::fromType<Qt::Key>().keyToValue(("Key_" + name).toLatin1().constData(),
                                                              &known);
    if (!known) {
        Shell::instance()->log(u"Hands: no key %1"_s.arg(name));
        return false;
    }
    const Qt::KeyboardModifiers held = modifiersNamed(modifiers);
    sendKey(target, key, held, textOfKey(key, name, held));
    return true;
}

bool Hands::preedit(QQuickItem *target, const QString &text)
{
    if (!allowed(target))
        return false;
    QList<QInputMethodEvent::Attribute> attributes;
    attributes.append({QInputMethodEvent::Cursor, int(text.size()), 1, QVariant()});
    QTextCharFormat underline;
    underline.setFontUnderline(true);
    attributes.append({QInputMethodEvent::TextFormat, 0, int(text.size()), underline});
    QInputMethodEvent composition(text, attributes);
    QCoreApplication::sendEvent(target, &composition);
    return true;
}

bool Hands::commit(QQuickItem *target, const QString &text)
{
    if (!allowed(target))
        return false;
    QInputMethodEvent committed;
    committed.setCommitString(text);
    QCoreApplication::sendEvent(target, &committed);
    return true;
}

bool Hands::closeWindow(QWindow *window)
{
    if (!Shell::instance()->dev() || !window)
        return false;
    QWindowSystemInterface::handleCloseEvent<Delivery>(window);
    return true;
}

bool Hands::click(QQuickItem *item, double x, double y)
{
    if (!allowedWithWindow(item))
        return false;
    QQuickWindow *window = item->window();
    const QPointF at = item->mapToScene(QPointF(x, y));
    mouse(window, at, Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
    mouse(window, at, Qt::LeftButton, Qt::LeftButton, QEvent::MouseButtonPress);
    mouse(window, at, Qt::NoButton, Qt::LeftButton, QEvent::MouseButtonRelease);
    return true;
}

bool Hands::drag(QQuickItem *item, double x, double y, double dx, double dy, int steps,
                 int stepMs, int holdMs)
{
    if (!allowedWithWindow(item))
        return false;
    QQuickWindow *window = item->window();
    const QPointF from = item->mapToScene(QPointF(x, y));
    const QPointF by(dx, dy);
    const int stepCount = std::max(1, steps);
    mouse(window, from, Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
    mouse(window, from, Qt::LeftButton, Qt::LeftButton, QEvent::MouseButtonPress);
    for (int i = 1; i <= stepCount; ++i) {
        if (stepMs > 0)
            waitWithEventsRunning(stepMs);
        mouse(window, from + by * (double(i) / stepCount), Qt::LeftButton, Qt::NoButton,
              QEvent::MouseMove);
    }
    if (holdMs > 0)
        waitWithEventsRunning(holdMs);
    mouse(window, from + by, Qt::NoButton, Qt::LeftButton, QEvent::MouseButtonRelease);
    return true;
}

bool Hands::hover(QQuickItem *item, double x, double y)
{
    if (!allowedWithWindow(item))
        return false;
    mouse(item->window(), item->mapToScene(QPointF(x, y)), Qt::NoButton, Qt::NoButton,
          QEvent::MouseMove);
    return true;
}

bool Hands::leave(QQuickItem *item)
{
    if (!allowedWithWindow(item))
        return false;
    QWindowSystemInterface::handleLeaveEvent<Delivery>(item->window());
    return true;
}

bool Hands::wheel(QQuickItem *item, double x, double y, double notches)
{
    if (!allowedWithWindow(item))
        return false;
    QQuickWindow *window = item->window();
    const QPointF at = item->mapToScene(QPointF(x, y));
    mouse(window, at, Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
    QWindowSystemInterface::handleWheelEvent(window, at, window->mapToGlobal(at), QPoint(),
                                             QPoint(0, int(-kWheelUnitsPerNotch * notches)));
    QWindowSystemInterface::flushWindowSystemEvents();
    return true;
}

bool Hands::press(QQuickItem *item, double x, double y, const QString &button,
                  const QString &modifiers, int ms)
{
    if (!allowedWithWindow(item))
        return false;
    QQuickWindow *window = item->window();
    const QPointF at = item->mapToScene(QPointF(x, y));
    const Qt::MouseButton pressed = buttonNamed(button);
    const Qt::KeyboardModifiers held = modifiersNamed(modifiers);
    mouse(window, at, Qt::NoButton, Qt::NoButton, QEvent::MouseMove, held);
    mouse(window, at, pressed, pressed, QEvent::MouseButtonPress, held);
    if (ms > 0)
        waitWithEventsRunning(ms);
    mouse(window, at, Qt::NoButton, pressed, QEvent::MouseButtonRelease, held);
    return true;
}

bool Hands::scroll(QQuickItem *item, double x, double y, double dx, double dy, int steps,
                   int stepMs)
{
    if (!allowedWithWindow(item))
        return false;
    QQuickWindow *window = item->window();
    const QPointF at = item->mapToScene(QPointF(x, y));
    const int stepCount = std::max(1, steps);
    const QPoint step(qRound(dx / stepCount), qRound(dy / stepCount));
    mouse(window, at, Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
    touchpadScroll(window, at, {}, Qt::ScrollBegin);
    for (int i = 0; i < stepCount; ++i) {
        waitWithEventsRunning(stepMs);
        touchpadScroll(window, at, step, Qt::ScrollUpdate);
    }
    touchpadScroll(window, at, {}, Qt::ScrollEnd);
    return true;
}

bool Hands::pinch(QQuickItem *item, double x, double y, double scale, int steps, int stepMs)
{
    if (!allowedWithWindow(item) || scale <= 0)
        return false;
    QQuickWindow *window = item->window();
    const QPointF at = item->mapToScene(QPointF(x, y));
    const int stepCount = std::max(1, steps);
    const double scalePerStep = std::pow(scale, 1.0 / stepCount);
    mouse(window, at, Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
    touchpadPinch(window, at, Qt::BeginNativeGesture, 0);
    for (int i = 0; i < stepCount; ++i) {
        waitWithEventsRunning(stepMs);
        touchpadPinch(window, at, Qt::ZoomNativeGesture, scalePerStep - 1);
    }
    touchpadPinch(window, at, Qt::EndNativeGesture, 0);
    return true;
}
