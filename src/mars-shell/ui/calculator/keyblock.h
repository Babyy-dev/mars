#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

#include "key.h"

struct KeyBlock
{
    Q_GADGET
    QML_VALUE_TYPE(keyBlock)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(int columns MEMBER columns)
    Q_PROPERTY(int rows READ rows)
    Q_PROPERTY(QList<Key> keys MEMBER keys)

public:
    QString name;
    int columns = 1;
    QList<Key> keys;

    int rows() const { return int((keys.size() + columns - 1) / columns); }

    friend bool operator==(const KeyBlock &, const KeyBlock &) = default;
};
