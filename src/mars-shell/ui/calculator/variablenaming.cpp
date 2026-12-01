#include "variablenaming.h"

#include <algorithm>

#include "memoryname.h"

namespace {

bool isOneLetter(const QString &name)
{
    return name.size() == 1 && name.front().isLetter();
}

bool capitalsFirst(const NameLetter &left, const NameLetter &right)
{
    const QChar leftLetter = left.letter.front();
    const QChar rightLetter = right.letter.front();
    if (leftLetter.isUpper() != rightLetter.isUpper())
        return leftLetter.isUpper();
    return leftLetter < rightLetter;
}

}

QList<NameLetter> lettersToStoreIn(const QStringList &freeLetters, const QStringList &variableNames)
{
    QList<NameLetter> letters;
    for (const QString &letter : freeLetters)
        letters.append({.letter = letter});
    for (const QString &name : variableNames)
        if (isOneLetter(name))
            letters.append({.letter = name, .taken = true});
    std::ranges::sort(letters, capitalsFirst);
    return letters;
}

QString nextMatrixName(const QStringList &freeLetters)
{
    const auto found = std::ranges::find_if(freeLetters, [](const QString &letter) {
        return isOneLetter(letter) && letter.front().isUpper() && letter != kMemoryName;
    });
    return found == freeLetters.end() ? QString() : *found;
}

void VariableNaming::setFreeLetters(const QStringList &freeLetters)
{
    if (freeLetters == m_freeLetters)
        return;
    m_freeLetters = freeLetters;
    Q_EMIT freeLettersChanged();
    updateLetters();
    const QString matrixName = nextMatrixName(m_freeLetters);
    if (matrixName == m_matrixName)
        return;
    m_matrixName = matrixName;
    Q_EMIT matrixNameChanged();
}

void VariableNaming::setVariableNames(const QStringList &variableNames)
{
    if (variableNames == m_variableNames)
        return;
    m_variableNames = variableNames;
    Q_EMIT variableNamesChanged();
    updateLetters();
}

void VariableNaming::updateLetters()
{
    const QList<NameLetter> letters = lettersToStoreIn(m_freeLetters, m_variableNames);
    if (letters == m_letters)
        return;
    m_letters = letters;
    Q_EMIT lettersChanged();
}
