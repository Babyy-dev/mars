#pragma once

#include <QString>
#include <optional>

struct BracketProblem
{
    QString problem;
    int position = 0;
};

std::optional<BracketProblem> unbalancedBracket(const QString &text);
