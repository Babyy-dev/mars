#pragma once

#include <QList>
#include <QObject>
#include <QQmlListProperty>
#include <QQuickItem>
#include <QtQml/qqmlregistration.h>

class SurfaceItems : public QObject
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_CLASSINFO("DefaultProperty", "data")
    Q_PROPERTY(QQmlListProperty<QObject> data READ data)
    Q_PROPERTY(QQuickItem *contentItem READ contentItem CONSTANT)
public:
    explicit SurfaceItems(QObject *parent = nullptr);
    ~SurfaceItems() override;

    QQmlListProperty<QObject> data();
    QQuickItem *contentItem() const { return m_content; }

private:
    static void dataAppend(QQmlListProperty<QObject> *, QObject *);
    static qsizetype dataCount(QQmlListProperty<QObject> *);
    static QObject *dataAt(QQmlListProperty<QObject> *, qsizetype);
    static void dataClear(QQmlListProperty<QObject> *);

    QQuickItem *m_content;
    QList<QObject *> m_data;
};
