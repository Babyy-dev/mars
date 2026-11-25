#pragma once

#include <QColor>
#include <QQuickPaintedItem>
#include <QTimer>
#include <QtQml/qqmlregistration.h>

class OnScreen;

class CoffeeCup : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
    Q_PROPERTY(int size READ size WRITE setSize NOTIFY sizeChanged)
    Q_PROPERTY(double level READ level WRITE setLevel NOTIFY levelChanged)
    Q_PROPERTY(bool steaming READ steaming WRITE setSteaming NOTIFY steamingChanged)
public:
    explicit CoffeeCup(QQuickItem *parent = nullptr);
    QColor color() const { return m_color; }
    void setColor(const QColor &c);
    int size() const { return m_size; }
    void setSize(int s);
    double level() const { return m_level; }
    void setLevel(double l);
    bool steaming() const { return m_steaming; }
    void setSteaming(bool on);

    void paint(QPainter *p) override;

Q_SIGNALS:
    void colorChanged();
    void sizeChanged();
    void levelChanged();
    void steamingChanged();

private:
    void measure();
    void followScreen();
    void paintCup(QPainter *p) const;
    void paintSteam(QPainter *p) const;

    QColor m_color = Qt::white;
    int m_size = 11;
    double m_level = 1.0;
    bool m_steaming = false;
    int m_pose = 0;
    QTimer m_step;
    OnScreen *m_screen;
};
