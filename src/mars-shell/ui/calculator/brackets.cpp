#include "brackets.h"

#include <QList>

using namespace Qt::StringLiterals;

namespace {

QChar closerOf(QChar opener)
{
    return opener == u'(' ? u')' : u']';
}

bool opens(QChar character)
{
    return character == u'(' || character == u'[';
}

bool closes(QChar character)
{
    return character == u')' || character == u']';
}

}

std::optional<BracketProblem> unbalancedBracket(const QString &text)
{
    QList<int> openPositions;
    for (int position = 0; position < text.size(); ++position) {
        const QChar character = text[position];
        if (opens(character)) {
            openPositions.append(position);
            continue;
        }
        if (!closes(character))
            continue;
        if (openPositions.isEmpty())
            return BracketProblem{u"extra closing bracket"_s, position};
        if (closerOf(text[openPositions.takeLast()]) != character)
            return BracketProblem{u"brackets don't match"_s, position};
    }
    if (!openPositions.isEmpty())
        return BracketProblem{u"missing closing bracket"_s, openPositions.last()};
    return std::nullopt;
}
