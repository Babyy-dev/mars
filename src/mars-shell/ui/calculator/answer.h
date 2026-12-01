#pragma once

#include <QDate>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

struct Answer
{
    Q_GADGET
    QML_VALUE_TYPE(answer)
    Q_PROPERTY(QString expression MEMBER expression)
    Q_PROPERTY(QString result MEMBER result)
    Q_PROPERTY(QString exact MEMBER exact)
    Q_PROPERTY(bool approximate MEMBER approximate)
    Q_PROPERTY(QString error MEMBER error)
    Q_PROPERTY(int errorPosition MEMBER errorPosition)
    Q_PROPERTY(QString tex MEMBER tex)
    Q_PROPERTY(int rows MEMBER rows)
    Q_PROPERTY(int columns MEMBER columns)
    Q_PROPERTY(QStringList cells MEMBER cells)
    Q_PROPERTY(QDate ratesDate MEMBER ratesDate)

public:
    QString expression;
    QString result;
    QString exact;
    bool approximate = false;
    QString error;
    int errorPosition = -1;
    QString tex;
    int rows = 0;
    int columns = 0;
    QStringList cells;
    QDate ratesDate;

    friend bool operator==(const Answer &, const Answer &) = default;
};
