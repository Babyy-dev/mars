#pragma once

#include <QColor>
#include <QList>
#include <QPointF>
#include <QQuickItem>
#include <QtQml/qqmlregistration.h>

class InkStroke : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QList<QPointF> points READ points WRITE setPoints NOTIFY pointsChanged)
    Q_PROPERTY(QColor tail MEMBER m_tail NOTIFY looksChanged)
    Q_PROPERTY(QColor head MEMBER m_head NOTIFY looksChanged)
public:
    explicit InkStroke(QQuickItem *parent = nullptr);

    QList<QPointF> points() const { return m_points; }
    void setPoints(const QList<QPointF> &points);
    Q_INVOKABLE void add(QPointF point);
    Q_INVOKABLE void clear();

Q_SIGNALS:
    void pointsChanged();
    void looksChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;

private:
    QList<QPointF> m_points;
    QColor m_tail = Qt::white, m_head = Qt::white;
};
