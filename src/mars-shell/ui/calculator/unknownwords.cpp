#include "unknownwords.h"

#include <QList>
#include <algorithm>
#include <libqalculate/qalculate.h>
#include <string>
#include <vector>

#include "runtogetherunits.h"

namespace {

struct Unknowns
{
    std::vector<std::string> symbols;
    std::vector<const Unit *> bareUnits;

    bool empty() const { return symbols.empty() && bareUnits.empty(); }
};

struct Word
{
    QString text;
    int position = 0;
};

bool hasUnitFreeFactor(const MathStructure &product)
{
    for (size_t factor = 0; factor < product.size(); ++factor) {
        if (!product[factor].containsType(STRUCT_UNIT))
            return true;
    }
    return false;
}

void collect(const MathStructure &node, bool measured, Unknowns &unknowns)
{
    if (node.isSymbolic()) {
        unknowns.symbols.push_back(node.symbol());
        return;
    }
    if (node.isUnit()) {
        if (!measured)
            unknowns.bareUnits.push_back(node.unit());
        return;
    }
    if (node.isPower()) {
        collect(node[0], measured, unknowns);
        collect(node[1], false, unknowns);
        return;
    }
    const bool childrenMeasured = node.isMultiplication() && (measured || hasUnitFreeFactor(node));
    for (size_t child = 0; child < node.size(); ++child)
        collect(node[child], childrenMeasured, unknowns);
}

bool isNameCharacter(QChar character)
{
    return character.isLetterOrNumber() || character == u'_';
}

QList<Word> wordsOf(const QString &text)
{
    QList<Word> words;
    int position = 0;
    while (position < text.size()) {
        if (!isNameCharacter(text[position])) {
            ++position;
            continue;
        }
        int start = position;
        while (position < text.size() && isNameCharacter(text[position]))
            ++position;
        while (start < position && text[start].isDigit())
            ++start;
        if (start < position)
            words.append({text.sliced(start, position - start), start});
    }
    return words;
}

bool mentionsAny(const MathStructure &node, const std::vector<const Unit *> &units)
{
    if (node.isUnit())
        return std::ranges::find(units, node.unit()) != units.end();
    for (size_t child = 0; child < node.size(); ++child) {
        if (mentionsAny(node[child], units))
            return true;
    }
    return false;
}

bool namesUnknown(Calculator &calculator, const Word &word, const Unknowns &unknowns,
                  const ParseOptions &options)
{
    const std::string name = word.text.toStdString();
    if (std::ranges::find(unknowns.symbols, name) != unknowns.symbols.end())
        return true;
    if (unknowns.bareUnits.empty())
        return false;
    calculator.beginTemporaryStopMessages();
    MathStructure alone = calculator.parse(name, options);
    calculator.endTemporaryStopMessages();
    expandRunTogetherUnits(calculator, alone, options);
    return mentionsAny(alone, unknowns.bareUnits);
}

QString nameOfFirst(const Unknowns &unknowns)
{
    if (!unknowns.symbols.empty())
        return QString::fromStdString(unknowns.symbols.front());
    return QString::fromStdString(unknowns.bareUnits.front()->name());
}

}

std::optional<UnknownWord> firstUnknownWord(Calculator &calculator, const MathStructure &parsed,
                                            const QString &text, const ParseOptions &options)
{
    Unknowns unknowns;
    collect(parsed, false, unknowns);
    if (unknowns.empty())
        return std::nullopt;
    for (const Word &word : wordsOf(text)) {
        if (namesUnknown(calculator, word, unknowns, options))
            return UnknownWord{word.text, word.position};
    }
    return UnknownWord{nameOfFirst(unknowns)};
}
