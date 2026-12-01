#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

struct NameLetter
{
    Q_GADGET
    QML_VALUE_TYPE(nameLetter)
    Q_PROPERTY(QString letter MEMBER letter)
    Q_PROPERTY(bool taken MEMBER taken)

public:
    QString letter;
    bool taken = false;

    friend bool operator==(const NameLetter &, const NameLetter &) = default;
};
