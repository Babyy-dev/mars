#pragma once

#include <QObject>
#include <QPointF>
#include <QRectF>
#include <QSizeF>
#include <QtQml/qqmlregistration.h>
#include <sys/types.h>

#include "mars_hypr/pinch.hpp"

class Q_DECL_HIDDEN PinchState : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(Phase phase READ phase NOTIFY changed)
    Q_PROPERTY(QPointF from READ from NOTIFY changed)
    Q_PROPERTY(double z READ z NOTIFY changed)
    Q_PROPERTY(double grip READ grip NOTIFY changed)
    Q_PROPERTY(bool settled READ settled NOTIFY changed)
public:
    enum Phase { Idle, Held, Opening, Closing, Open, SpreadHeld, SpreadEnter, SpreadReopen };
    Q_ENUM(Phase)
    enum Reading { Current, Waiting, Replaced };
    Q_ENUM(Reading)

    explicit PinchState(QObject *parent = nullptr) : QObject(parent) {}
    ~PinchState() override;

    Phase phase() const { return Phase(m_data.phase); }
    QPointF from() const { return {m_data.from.x, m_data.from.y}; }
    double z() const { return m_z; }
    double grip() const { return m_grip; }
    bool settled() const { return m_settled; }

    Q_INVOKABLE void attach();
    Q_INVOKABLE Reading refresh(int serial);
    Q_INVOKABLE QPointF offset(QRectF slot, QSizeF screen, double z, double grip) const;

Q_SIGNALS:
    void changed();

private:
    void unmap();

    const mars_hypr::pinch::SShared *m_shared = nullptr;
    dev_t m_device = 0;
    ino_t m_inode = 0;
    mars_hypr::pinch::SData m_data;
    double m_z = 0;
    double m_grip = 0;
    bool m_settled = true;
};
