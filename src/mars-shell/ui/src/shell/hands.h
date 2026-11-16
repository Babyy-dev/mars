#pragma once

#include <QObject>
#include <QtQml/qqmlregistration.h>

class QQuickItem;
class QWindow;

class Hands : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    explicit Hands(QObject *parent = nullptr) : QObject(parent) {}
    Q_INVOKABLE bool type(QQuickItem *target, const QString &text);
    Q_INVOKABLE bool key(QQuickItem *target, const QString &name, const QString &modifiers = {});
    Q_INVOKABLE bool preedit(QQuickItem *target, const QString &text);
    Q_INVOKABLE bool commit(QQuickItem *target, const QString &text);
    Q_INVOKABLE bool click(QQuickItem *item, double x, double y);
    Q_INVOKABLE bool drag(QQuickItem *item, double x, double y, double dx, double dy,
                          int steps = 10, int stepMs = 0, int holdMs = 0);
    Q_INVOKABLE bool hover(QQuickItem *item, double x, double y);
    Q_INVOKABLE bool leave(QQuickItem *item);
    Q_INVOKABLE bool wheel(QQuickItem *item, double x, double y, double notches);
    Q_INVOKABLE bool scroll(QQuickItem *item, double x, double y, double dx, double dy, int steps,
                            int stepMs);
    Q_INVOKABLE bool pinch(QQuickItem *item, double x, double y, double scale, int steps,
                           int stepMs);
    Q_INVOKABLE bool press(QQuickItem *item, double x, double y, const QString &button = {},
                           const QString &modifiers = {}, int ms = 0);
    Q_INVOKABLE bool closeWindow(QWindow *window);
};
