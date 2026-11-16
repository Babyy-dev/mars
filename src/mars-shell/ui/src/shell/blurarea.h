#pragma once

#include <QQuickItem>
#include <QRegion>
#include <QtQml/qqmlregistration.h>

class QQuickWindow;

class BlurArea : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(double radius READ radius WRITE setRadius NOTIFY radiusChanged)
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
public:
    explicit BlurArea(QQuickItem *parent = nullptr);
    ~BlurArea() override;
    double radius() const { return m_radius; }
    void setRadius(double r);
    bool active() const { return m_active; }
    void setActive(bool a);
    void addTo(QRegion &region) const;
    static QList<BlurArea *> in(QQuickWindow *window);

Q_SIGNALS:
    void radiusChanged();
    void activeChanged();

protected:
    void itemChange(ItemChange change, const ItemChangeData &data) override;

private:
    bool hiddenByAncestor() const;

    double m_radius = 0;
    bool m_active = true;
};
