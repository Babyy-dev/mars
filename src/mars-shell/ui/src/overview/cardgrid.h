#pragma once

#include <QObject>
#include <QRectF>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

class CardGrid : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(int count MEMBER m_count WRITE setCount NOTIFY changed)
    Q_PROPERTY(qreal width MEMBER m_width WRITE setWidth NOTIFY changed)
    Q_PROPERTY(qreal height MEMBER m_height WRITE setHeight NOTIFY changed)
    Q_PROPERTY(qreal aspect MEMBER m_aspect WRITE setAspect NOTIFY changed)
    Q_PROPERTY(QVariantList rects READ rects NOTIFY laidOut)
    Q_PROPERTY(int columns READ columns NOTIFY laidOut)
public:
    explicit CardGrid(QObject *parent = nullptr) : QObject(parent) {}

    void setCount(int count);
    void setWidth(qreal width);
    void setHeight(qreal height);
    void setAspect(qreal aspect);
    QVariantList rects() const { return m_rects; }
    int columns() const { return m_columns; }

Q_SIGNALS:
    void changed();
    void laidOut();

private:
    template <typename T> void set(T &member, const T &value);
    void layOut();

    int m_count = 0;
    qreal m_width = 0, m_height = 0, m_aspect = 1;
    QVariantList m_rects;
    int m_columns = 1;
};
