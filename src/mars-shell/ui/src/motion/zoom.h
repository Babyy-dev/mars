#pragma once

#include <QObject>
#include <QPointer>
#include <QtQml/qqmlregistration.h>

#include "spring.h"

class Zoom : public QObject, public Animated
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(double value READ value NOTIFY valueChanged)
    Q_PROPERTY(bool moving READ moving NOTIFY movingChanged)
    Q_PROPERTY(double followRate MEMBER m_followRate NOTIFY followRateChanged)
public:
    enum Curve { EaseOut, EaseInOut };
    Q_ENUM(Curve)

    explicit Zoom(QObject *parent = nullptr) : QObject(parent) {}
    ~Zoom() override;

    double value() const { return m_value; }
    bool moving() const { return m_mode != Mode::Still; }

    Q_INVOKABLE void ease(double to, int ms, Curve curve);
    Q_INVOKABLE void follow(double target);
    Q_INVOKABLE void jump(double value);

    bool advance(double dt) override;
    bool finish() override;

Q_SIGNALS:
    void valueChanged();
    void movingChanged();
    void followRateChanged();
    void arrived();

private:
    enum class Mode { Still, Easing, Following };

    void setMode(Mode mode);
    void attach();
    double curved(double t) const;

    Mode m_mode = Mode::Still;
    double m_value = 0, m_from = 0, m_to = 0, m_elapsed = 0, m_seconds = 0, m_target = 0;
    double m_followRate = 0;
    Curve m_curve = EaseOut;
    QPointer<FrameClock> m_clock;
};
