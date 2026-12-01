#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

class CalculatorStart : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    explicit CalculatorStart(QObject *parent = nullptr) : QObject(parent) {}

    Q_INVOKABLE bool beingUpdated(const QString &loadError) const;
};
