#pragma once

#include <QString>
#include <QStringList>

#include "engine.h"

class MathStructure;
struct PrintOptions;

struct ResultForms
{
    QString result;
    QString exact;
    bool approximate = false;
};

struct Grid
{
    int rows = 0;
    int columns = 0;
    QStringList cells;
};

PrintOptions resultPrintOptions(Engine::NumberFormat numberFormat, int decimals);
ResultForms resultForms(const MathStructure &value, const PrintOptions &options);
Grid gridOf(const MathStructure &value, const PrintOptions &options);
PrintOptions editablePrintOptions();
