#pragma once

#include <QMutex>
#include <QObject>
#include <QPointer>
#include <QStringList>

class QQuickWindow;
class QQuickItem;

class FrameTiming : public QObject
{
    Q_OBJECT
public:
    static bool enabled();
    static bool everyFrame();
    static void attach(QQuickWindow *window, const QString &name);
    static void mark(QQuickItem *item, const QString &tag);
    static void reshown(QQuickWindow *window);

private:
    FrameTiming(QQuickWindow *window, const QString &name);
    void synced();
    void swapped();
    void animated();
    void traceFrame();

    static constexpr int kFirstFrames = 4;

    QPointer<QQuickWindow> m_window;
    QString m_name;
    QMutex m_lock;
    QStringList m_pending;
    int m_firstFramesLeft = kFirstFrames;
    bool m_firstSwapPending = false;
    quint64 m_frame = 0;
    bool m_springMoved = false;
    double m_animatedAt = 0, m_frameBegunAt = 0, m_syncedAt = 0, m_renderedAt = 0;
};
