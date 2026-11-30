#include "throw.h"

#include "mars_hypr/spring_shape.hpp"
#include "mars_hypr/throw.hpp"
#include "spring.h"

namespace {

mars_hypr::SVec vecOf(QPointF point)
{
    return {point.x(), point.y()};
}

mars_hypr::SRect rectOf(const QRectF &rect)
{
    return {rect.x(), rect.y(), rect.width(), rect.height()};
}

}

void Throw::setCarry(double carry)
{
    if (m_carry == carry)
        return;
    m_carry = carry;
    Q_EMIT carryChanged();
}

void Throw::hold(QPointF pointer)
{
    m_handSpeed.clear();
    follow(pointer);
}

void Throw::follow(QPointF pointer)
{
    m_handSpeed.add(vecOf(pointer), monotonicNow());
}

QPointF Throw::letGo()
{
    const mars_hypr::SVec velocity = m_handSpeed.at(monotonicNow());
    m_handSpeed.clear();
    return {velocity.x, velocity.y};
}

QPointF Throw::rest(QRectF thrown, QPointF velocity, QRectF area) const
{
    mars_hypr::SAimParams params;
    params.carry = m_carry;
    const mars_hypr::SAim aim = mars_hypr::aim(rectOf(thrown), vecOf(velocity), rectOf(area), params);
    if (aim.kind == mars_hypr::eAim::DROP)
        return thrown.topLeft();
    return {aim.rest.x, aim.rest.y};
}

double Throw::glideSpeed(double distance, double towardRest, QPointF feel) const
{
    const mars_hypr::SSpring spring = mars_hypr::springOf(feel.x(), feel.y());
    return mars_hypr::capSpeed(distance, towardRest, mars_hypr::THROW_OVERSHOOT_PX, spring);
}
