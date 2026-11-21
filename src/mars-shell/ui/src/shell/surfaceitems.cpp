#include "surfaceitems.h"

SurfaceItems::SurfaceItems(QObject *parent) : QObject(parent), m_content(new QQuickItem)
{
    m_content->setParent(this);
}

SurfaceItems::~SurfaceItems()
{
    delete m_content;
}

QQmlListProperty<QObject> SurfaceItems::data()
{
    return {this, nullptr, &SurfaceItems::dataAppend, &SurfaceItems::dataCount,
            &SurfaceItems::dataAt, &SurfaceItems::dataClear};
}

void SurfaceItems::dataAppend(QQmlListProperty<QObject> *list, QObject *object)
{
    auto *self = static_cast<SurfaceItems *>(list->object);
    self->m_data.append(object);
    if (auto *item = qobject_cast<QQuickItem *>(object))
        item->setParentItem(self->m_content);
    object->setParent(self->m_content);
}

qsizetype SurfaceItems::dataCount(QQmlListProperty<QObject> *list)
{
    return static_cast<SurfaceItems *>(list->object)->m_data.size();
}

QObject *SurfaceItems::dataAt(QQmlListProperty<QObject> *list, qsizetype i)
{
    return static_cast<SurfaceItems *>(list->object)->m_data.value(i);
}

void SurfaceItems::dataClear(QQmlListProperty<QObject> *list)
{
    static_cast<SurfaceItems *>(list->object)->m_data.clear();
}
