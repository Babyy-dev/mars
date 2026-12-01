#include "variablestore.h"

#include <libqalculate/qalculate.h>

#include "resultforms.h"

using namespace Qt::StringLiterals;

namespace {

KnownVariable *ownVariable(Calculator &calculator, const std::string &name)
{
    Variable *variable = calculator.getActiveVariable(name);
    if (!variable || !variable->isLocal() || !variable->isKnown())
        return nullptr;
    return static_cast<KnownVariable *>(variable);
}

bool nameIsFree(Calculator &calculator, const std::string &name)
{
    return !calculator.variableNameTaken(name) && !calculator.functionNameTaken(name);
}

QStringList freeLetters(Calculator &calculator)
{
    QStringList letters;
    for (const QChar first : {u'A', u'a'}) {
        for (char16_t offset = 0; offset < 26; ++offset) {
            const QString letter(QChar(first.unicode() + offset));
            if (nameIsFree(calculator, letter.toStdString()))
                letters.append(letter);
        }
    }
    return letters;
}

StoredVariable stored(KnownVariable &variable)
{
    const MathStructure &value = variable.get();
    const Grid grid = gridOf(value, editablePrintOptions());
    return {.name = QString::fromStdString(variable.name()),
            .value = resultForms(value, resultPrintOptions(Engine::NumberFormat::Normal, 0)).result,
            .rows = grid.rows,
            .columns = grid.columns,
            .cells = grid.cells};
}

QString memoryText(Calculator &calculator)
{
    KnownVariable *memory = ownVariable(calculator, kMemoryName.toStdString());
    if (!memory || memory->get().isZero())
        return {};
    return stored(*memory).value;
}

std::string variablesFile()
{
    return buildPath(getLocalDataDir(), "definitions", "variables.xml");
}

}

std::optional<QString> variableNameProblem(Calculator &calculator, const QString &name)
{
    const std::string spelled = name.toStdString();
    if (!calculator.variableNameIsValid(spelled))
        return u"“%1” can't be a name"_s.arg(name);
    if (ownVariable(calculator, spelled) || nameIsFree(calculator, spelled))
        return std::nullopt;
    return u"“%1” is already taken"_s.arg(name);
}

bool hasVariable(Calculator &calculator, const QString &name)
{
    return ownVariable(calculator, name.toStdString()) != nullptr;
}

void keepVariable(Calculator &calculator, const QString &name, const MathStructure &value)
{
    const std::string spelled = name.toStdString();
    if (KnownVariable *existing = ownVariable(calculator, spelled)) {
        existing->set(value);
        return;
    }
    calculator.addVariable(new KnownVariable("", spelled, value));
}

bool destroyVariable(Calculator &calculator, const QString &name)
{
    KnownVariable *variable = ownVariable(calculator, name.toStdString());
    if (!variable)
        return false;
    variable->destroy();
    return true;
}

bool saveVariables(Calculator &calculator)
{
    recursiveMakeDir(buildPath(getLocalDataDir(), "definitions"));
    return calculator.saveVariables(variablesFile().c_str()) >= 0;
}

VariablesSnapshot variablesSnapshot(Calculator &calculator)
{
    VariablesSnapshot snapshot{.freeLetters = freeLetters(calculator),
                               .memory = memoryText(calculator)};
    for (Variable *variable : calculator.variables) {
        if (variable->isActive() && variable->isLocal() && variable->isKnown())
            snapshot.variables.append(stored(*static_cast<KnownVariable *>(variable)));
    }
    return snapshot;
}
