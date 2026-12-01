#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

enum class KeyCommand {
    Insert,
    MatrixFunction,
    Equals,
    Clear,
    Backspace,
    Negate,
    Shift,
    Matrix,
    Store,
    MemoryAdd,
    MemorySubtract
};

struct Key
{
    Q_GADGET
    QML_VALUE_TYPE(key)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString label MEMBER label)
    Q_PROPERTY(QString kind MEMBER kind)
    Q_PROPERTY(QString secondLabel MEMBER secondLabel)
    Q_PROPERTY(bool more MEMBER more)
    Q_PROPERTY(bool isShift READ isShift)

public:
    QString name;
    QString label;
    QString kind;
    KeyCommand command = KeyCommand::Insert;
    QString insert;
    QString secondLabel;
    QString secondInsert;
    KeyCommand secondCommand = KeyCommand::Insert;
    bool more = false;

    bool isShift() const { return command == KeyCommand::Shift; }
    bool hasSecondFunction() const { return !secondLabel.isEmpty(); }
    Key secondFunction() const
    {
        return {.name = name,
                .label = secondLabel,
                .kind = kind,
                .command = secondCommand,
                .insert = secondInsert};
    }

    friend bool operator==(const Key &, const Key &) = default;
};
