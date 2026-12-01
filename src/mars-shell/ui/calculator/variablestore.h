#pragma once

#include <QList>
#include <QString>
#include <QStringList>
#include <optional>

#include "memoryname.h"
#include "variablelist.h"

class Calculator;
class MathStructure;

struct VariablesSnapshot
{
    QList<StoredVariable> variables;
    QStringList freeLetters;
    QString memory;
};

enum class MemoryChange { Add, Subtract };

std::optional<QString> variableNameProblem(Calculator &calculator, const QString &name);
bool hasVariable(Calculator &calculator, const QString &name);
void keepVariable(Calculator &calculator, const QString &name, const MathStructure &value);
bool destroyVariable(Calculator &calculator, const QString &name);
bool saveVariables(Calculator &calculator);
VariablesSnapshot variablesSnapshot(Calculator &calculator);
