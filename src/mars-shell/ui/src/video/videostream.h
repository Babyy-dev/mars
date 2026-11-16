#pragma once

#include <QFileSystemWatcher>
#include <QMutex>
#include <QObject>
#include <QSize>
#include <QString>
#include <QTimer>
#include <atomic>

#include <gst/app/gstappsink.h>
#include <gst/gst.h>

class VideoStream : public QObject
{
    Q_OBJECT
public:
    enum class Direction { Upright, TurnedLeft, UpsideDown, TurnedRight, Mirrored };

    explicit VideoStream(QObject *parent = nullptr);
    ~VideoStream() override;

    void play(const QString &path);
    void stop();
    void setPaused(bool paused);
    void setDirection(Direction direction);
    GstSample *takeNewest();
    quint64 generation() const { return m_generation; }

Q_SIGNALS:
    void frameArrived(QSize size);

private:
    void open();
    bool openPipe();
    void close();
    void waitForPipe();
    void failed(quint64 generation, const QString &why);
    void playAgain(quint64 generation);
    void keep(GstSample *sample);
    QByteArray pipelineFrom(const QByteArray &source, bool paced) const;
    static GstFlowReturn sampleReady(GstAppSink *sink, gpointer self);
    static GstFlowReturn prerollReady(GstAppSink *sink, gpointer self);
    static gboolean allocationAsked(GstAppSink *sink, GstQuery *query, gpointer self);
    static GstBusSyncReply busMessage(GstBus *bus, GstMessage *message, gpointer self);

    QString m_path;
    Direction m_direction = Direction::Upright;
    GstElement *m_pipeline = nullptr;
    int m_fd = -1;
    bool m_paused = false;
    std::atomic<quint64> m_generation = 0;
    QFileSystemWatcher m_pipeWatch;
    QTimer m_retry;
    QMutex m_newestLock;
    GstSample *m_newest = nullptr;
    bool m_told = false;
};
