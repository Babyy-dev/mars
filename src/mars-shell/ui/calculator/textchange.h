#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

struct TextChange
{
    Q_GADGET
    QML_VALUE_TYPE(textChange)
    Q_PROPERTY(int from MEMBER from)
    Q_PROPERTY(int to MEMBER to)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(int selectionStart MEMBER selectionStart)
    Q_PROPERTY(int selectionEnd MEMBER selectionEnd)

public:
    int from = 0;
    int to = 0;
    QString text;
    int selectionStart = 0;
    int selectionEnd = 0;

    friend bool operator==(const TextChange &, const TextChange &) = default;
};
