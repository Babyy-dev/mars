#pragma once

#include <QObject>
#include <QRegion>

class QQuickWindow;
struct ext_background_effect_surface_v1;

class BackgroundEffect : public QObject
{
    Q_OBJECT
public:
    explicit BackgroundEffect(QQuickWindow *window);
    ~BackgroundEffect() override;

    void release();

private:
    void surfaceCreated();
    void collect();
    void send(const QRegion &region);

    QQuickWindow *m_window;
    ext_background_effect_surface_v1 *m_effect = nullptr;
    QRegion m_sent;
    bool m_hasSent = false;
};
