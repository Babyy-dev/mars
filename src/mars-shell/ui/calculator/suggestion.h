#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

struct Suggestion
{
    Q_GADGET
    QML_VALUE_TYPE(suggestion)
    Q_PROPERTY(QString name MEMBER name FINAL)
    Q_PROPERTY(QString title MEMBER title FINAL)
    Q_PROPERTY(QString group MEMBER group FINAL)
    Q_PROPERTY(QString insertion MEMBER insertion FINAL)

public:
    QString name;
    QString title;
    QString group;
    QString insertion;

    friend bool operator==(const Suggestion &, const Suggestion &) = default;
};
