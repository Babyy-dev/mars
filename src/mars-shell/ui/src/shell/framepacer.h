#pragma once

#include <QElapsedTimer>
#include <QMutex>
#include <QObject>
#include <QTimer>

class QQuickWindow;

class FramePacer : public QObject
{
    Q_OBJECT
public:
    enum class Latency { Usual, Low };
    static void attachIf(QQuickWindow *window, Latency latency);

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    enum class Holds { Nothing, UpdateRequests };
    FramePacer(QQuickWindow *window, Holds holds);
    void reportSyncs();
    void holdUpdateRequests();
    void frameSynced();
    void frameEnded();
    void askAgainIfNeverEnded();
    void releaseLate();
    bool holdForFrameInFlight();
    bool holdUntilLate();
    double refreshMs() const;

    QQuickWindow *m_window;
    QMutex m_lock;
    bool m_inFlight = false;
    bool m_held = false;
    QElapsedTimer m_inFlightFor;
    QElapsedTimer m_sinceFrameEnded;
    QTimer m_lateRelease;
    QTimer m_giveUp;
    bool m_releasing = false;
};
