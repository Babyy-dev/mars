#pragma once

#include <QObject>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

struct MatrixCells
{
    Q_GADGET
    QML_VALUE_TYPE(matrixCells)
    Q_PROPERTY(int rows MEMBER rows)
    Q_PROPERTY(int columns MEMBER columns)
    Q_PROPERTY(QStringList cells MEMBER cells)
    Q_PROPERTY(bool shown READ shown)

public:
    int rows = 0;
    int columns = 0;
    QStringList cells;

    bool shown() const { return rows > 0 && columns > 0; }

    friend bool operator==(const MatrixCells &, const MatrixCells &) = default;
};
