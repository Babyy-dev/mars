#pragma once

#include <QObject>
#include <QPointer>
#include <QQmlParserStatus>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml/qqmlregistration.h>

#include "surfaceitems.h"

class QScreen;

class LockSurface : public SurfaceItems, public QQmlParserStatus
{
    Q_OBJECT
    QML_ELEMENT
    Q_INTERFACES(QQmlParserStatus)
    Q_PROPERTY(QString output READ output WRITE setOutput NOTIFY outputChanged)
    Q_PROPERTY(QQuickWindow *window READ window NOTIFY windowChanged)
    Q_PROPERTY(bool active READ active NOTIFY activeChanged)
    Q_PROPERTY(int width READ width NOTIFY sizeChanged)
    Q_PROPERTY(int height READ height NOTIFY sizeChanged)
public:
    explicit LockSurface(QObject *parent = nullptr);
    ~LockSurface() override;

    QString output() const { return m_output; }
    void setOutput(const QString &output);
    QQuickWindow *window() const { return m_window; }
    bool active() const { return m_window && m_window->isActive(); }
    int width() const;
    int height() const;

    void classBegin() override {}
    void componentComplete() override;

Q_SIGNALS:
    void outputChanged();
    void windowChanged();
    void activeChanged();
    void sizeChanged();
    void firstFrame();

private:

    QScreen *targetScreen() const;
    void followLock();
    void screenRemoved(QScreen *screen);
    void createWindow();
    void destroyWindow();

    QString m_output;
    QQuickWindow *m_window = nullptr;
    QPointer<QScreen> m_screen;
    bool m_complete = false;
    bool m_swapped = false;
};
