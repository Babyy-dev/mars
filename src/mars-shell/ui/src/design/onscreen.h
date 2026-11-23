#pragma once

#include <QObject>
#include <QPointer>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml/qqmlregistration.h>

class OnScreen : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("OnScreen is an attached property")
    QML_ATTACHED(OnScreen)
    Q_PROPERTY(bool shown READ shown NOTIFY shownChanged)
public:
    explicit OnScreen(QQuickItem *item);
    static OnScreen *qmlAttachedProperties(QObject *object);

    bool shown() const { return m_shown; }

Q_SIGNALS:
    void shownChanged();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    void follow();
    void check();

    QQuickItem *m_item;
    QPointer<QQuickWindow> m_window;
    bool m_shown = false;
};
