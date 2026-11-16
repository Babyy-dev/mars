#pragma once

#include <QColor>
#include <QQuickPaintedItem>
#include <QTimer>
#include <QtQml/qqmlregistration.h>
#include <chrono>
#include <vector>

class Clawd : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
    Q_PROPERTY(int size READ size WRITE setSize NOTIFY sizeChanged)
    Q_PROPERTY(bool lively MEMBER m_lively NOTIFY livelyChanged)
    Q_PROPERTY(double headroom READ headroom WRITE setHeadroom NOTIFY sizeChanged)
    Q_PROPERTY(QString mode READ mode WRITE setMode NOTIFY modeChanged)
public:
    struct Pose {
        double eye = 1.0;
        double lookX = 0, lookY = 0;
        double claws[2] = {0, 0};
        double legs[4] = {0, 0, 0, 0};
        double jump = 0;
        int snoreRise = -1;
        bool operator==(const Pose &o) const;
    };
    using Step = std::pair<Pose, std::chrono::milliseconds>;

    explicit Clawd(QQuickItem *parent = nullptr);
    QColor color() const { return m_color; }
    void setColor(const QColor &c);
    int size() const { return m_size; }
    void setSize(int s);
    double headroom() const { return m_headroom; }
    void setHeadroom(double h);
    QString mode() const { return m_mode; }
    void setMode(const QString &m);
    Q_INVOKABLE void hop();
    Q_INVOKABLE void wave();

    void paint(QPainter *p) override;

Q_SIGNALS:
    void colorChanged();
    void sizeChanged();
    void livelyChanged();
    void modeChanged();

protected:
    void itemChange(ItemChange change, const ItemChangeData &data) override;

private:
    Pose base() const;
    void act(std::vector<Step> steps);
    void play(std::vector<Step> steps);
    void nextStep();
    void idle();
    void idleInBar();
    void idleInPanel();
    static std::vector<Step> snore();
    void later(std::chrono::milliseconds delay, std::vector<Step> steps);
    void show(const Pose &p);
    void cancel();
    bool onScreen() const;
    void measure();

    QColor m_color = Qt::white;
    int m_size = 12;
    double m_headroom = 0;
    bool m_lively = false;
    QString m_mode = QStringLiteral("quiet");
    Pose m_pose;
    std::vector<Step> m_steps, m_pending;
    QTimer m_timer;
    bool m_laterArmed = false;
};
