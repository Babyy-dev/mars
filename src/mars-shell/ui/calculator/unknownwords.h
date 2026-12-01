#pragma once

#include <QString>
#include <optional>

class Calculator;
class MathStructure;
struct ParseOptions;

struct UnknownWord
{
    QString word;
    int position = -1;
};

std::optional<UnknownWord> firstUnknownWord(Calculator &calculator, const MathStructure &parsed,
                                            const QString &text, const ParseOptions &options);
