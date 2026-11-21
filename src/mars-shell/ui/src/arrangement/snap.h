#pragma once

#include <QObject>
#include <QPointF>
#include <QSizeF>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <vector>

#include "snapmath.h"

class Snap : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QSizeF size READ size WRITE setSize NOTIFY sizeChanged)
    Q_PROPERTY(QPointF held READ held WRITE setHeld NOTIFY heldChanged)
    Q_PROPERTY(QVariantList others READ others WRITE setOthers NOTIFY othersChanged)
    Q_PROPERTY(QVariantList avoiding READ avoiding WRITE setAvoiding NOTIFY avoidingChanged)
    Q_PROPERTY(QPointF landing READ landing NOTIFY landingChanged)
public:
    explicit Snap(QObject *parent = nullptr) : QObject(parent) {}

    QSizeF size() const { return m_size; }
    QPointF held() const { return m_held; }
    QVariantList others() const { return m_others; }
    QVariantList avoiding() const { return m_avoiding; }
    QPointF landing() const { return m_landing; }
    void setSize(const QSizeF &size);
    void setHeld(const QPointF &held);
    void setOthers(const QVariantList &others);
    void setAvoiding(const QVariantList &avoiding);

Q_SIGNALS:
    void sizeChanged();
    void heldChanged();
    void othersChanged();
    void avoidingChanged();
    void landingChanged();

private:
    void land();

    QSizeF m_size;
    QPointF m_held;
    QVariantList m_others;
    QVariantList m_avoiding;
    std::vector<arrangement::Box> m_boxes;
    std::vector<arrangement::Box> m_avoidedBoxes;
    QPointF m_landing;
};
