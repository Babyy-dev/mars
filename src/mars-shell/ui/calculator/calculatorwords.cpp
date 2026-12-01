#include "calculatorwords.h"

#include <libqalculate/qalculate.h>
#include <optional>

using namespace Qt::StringLiterals;

namespace {

const std::string kScratchCategory = "Temporary";

bool listed(const ExpressionItem &item)
{
    return item.isActive() && !item.isHidden();
}

QStringList namesOf(const ExpressionItem &item)
{
    QStringList names;
    for (size_t index = 1; index <= item.countNames(); ++index) {
        const ExpressionName &name = item.getName(index);
        const QString text = QString::fromStdString(name.name);
        if (names.contains(text))
            continue;
        if (name.reference)
            names.prepend(text);
        else
            names.append(text);
    }
    return names;
}

Word wordOf(const ExpressionItem &item, Words::Kind kind)
{
    return {.kind = kind,
            .names = namesOf(item),
            .title = QString::fromStdString(item.title()),
            .category = QString::fromStdString(item.category())};
}

std::optional<Words::Kind> variableKind(const Variable &variable)
{
    if (!variable.isKnown() || variable.category() == kScratchCategory)
        return std::nullopt;
    return variable.isLocal() ? Words::Kind::Variable : Words::Kind::Constant;
}

}

QList<Word> calculatorWords(Calculator &calculator)
{
    QList<Word> words;
    for (const Unit *unit : calculator.units) {
        if (listed(*unit))
            words.append(wordOf(*unit, Words::Kind::Unit));
    }
    for (const MathFunction *function : calculator.functions) {
        if (listed(*function))
            words.append(wordOf(*function, Words::Kind::Function));
    }
    for (const Variable *variable : calculator.variables) {
        if (!listed(*variable))
            continue;
        if (const std::optional<Words::Kind> kind = variableKind(*variable))
            words.append(wordOf(*variable, *kind));
    }
    return words;
}
