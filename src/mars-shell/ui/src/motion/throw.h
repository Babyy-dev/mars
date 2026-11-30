#pragma once

#include <QObject>
#include <QPointF>
#include <QRectF>
#include <QtQml/qqmlregistration.h>

#include "mars_hypr/release_speed.hpp"

class Q_DECL_HIDDEN Throw : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(double carry READ carry WRITE setCarry NOTIFY carryChanged)
public:
    explicit Throw(QObject *parent = nullptr) : QObject(parent) {}

    double carry() const { return m_carry; }
    void setCarry(double carry);

    Q_INVOKABLE void hold(QPointF pointer);
    Q_INVOKABLE void follow(QPointF pointer);
    Q_INVOKABLE QPointF letGo();
    Q_INVOKABLE QPointF rest(QRectF thrown, QPointF velocity, QRectF area) const;
    Q_INVOKABLE double glideSpeed(double distance, double towardRest, QPointF feel) const;

Q_SIGNALS:
    void carryChanged();

private:
    mars_hypr::CReleaseSpeed m_handSpeed;
    double m_carry = mars_hypr::SAimParams{}.carry;
};
