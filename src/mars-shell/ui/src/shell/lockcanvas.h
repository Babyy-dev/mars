#pragma once

#include <QElapsedTimer>
#include <QLocalServer>
#include <QPointer>
#include <QQmlParserStatus>
#include <QQuickItem>
#include <QTimer>
#include <QtQml/qqmlregistration.h>
#include <memory>
#include <set>

#include "offscreenscene.h"

class QLocalSocket;

class LockCanvas : public QObject, public QQmlParserStatus
{
    Q_OBJECT
    QML_ELEMENT
    Q_INTERFACES(QQmlParserStatus)
    Q_CLASSINFO("DefaultProperty", "content")
    Q_PROPERTY(QQuickItem *content READ content WRITE setContent NOTIFY contentChanged)
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(int canvasWidth READ canvasWidth NOTIFY connectedChanged)
    Q_PROPERTY(int canvasHeight READ canvasHeight NOTIFY connectedChanged)
public:
    explicit LockCanvas(QObject *parent = nullptr);
    ~LockCanvas() override;

    QQuickItem *content() const { return m_content; }
    void setContent(QQuickItem *content);
    bool connected() const { return m_scene != nullptr; }
    int canvasWidth() const { return m_size.width(); }
    int canvasHeight() const { return m_size.height(); }

    void classBegin() override {}
    void componentComplete() override;

Q_SIGNALS:
    void contentChanged();
    void connectedChanged();

private:
    void accept();
    void readLines();
    void heard(const QList<QByteArray> &words);
    void begin(QSize size);
    void end();
    bool mapBuffer(QSize size);
    void unmapBuffer();
    void wantFrame();
    void drawFrame();
    void send(const QByteArray &line);

    QPointer<QQuickItem> m_content;
    QString m_socketPath;
    QString m_bufferPath;
    QLocalServer m_server;
    QPointer<QLocalSocket> m_peer;
    std::unique_ptr<OffscreenScene> m_scene;
    QSize m_size;
    uchar *m_frames = nullptr;
    qsizetype m_framesBytes = 0;
    std::set<qsizetype> m_free;
    bool m_waitingForBuffer = false;
    bool m_held = false;
    QTimer m_frameTimer;
    QElapsedTimer m_sinceFrame;
};
