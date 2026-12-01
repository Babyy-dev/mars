#pragma once

#include <QObject>
#include <QString>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

namespace Words {
Q_NAMESPACE
QML_ELEMENT

enum class Kind { Unit, Constant, Function, Variable };
Q_ENUM_NS(Kind)

}

struct Word
{
    Words::Kind kind = Words::Kind::Unit;
    QStringList names;
    QString title;
    QString category;

    QString insertion(const QString &name) const
    {
        if (kind == Words::Kind::Function)
            return name + u'(';
        return name;
    }

    friend bool operator==(const Word &, const Word &) = default;
};
