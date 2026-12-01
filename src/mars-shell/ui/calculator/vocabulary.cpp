#include "vocabulary.h"

#include <algorithm>
#include <tuple>

using namespace Qt::StringLiterals;

namespace {

struct Match
{
    qsizetype word = 0;
    qsizetype name = 0;
    bool exact = false;
    bool sameCase = false;
    bool own = false;
    qsizetype length = 0;
    QString folded;

    auto rank() const { return std::tuple(!exact, !sameCase, !own, length, name, folded); }
};

}

QString groupName(const Word &word)
{
    if (!word.category.isEmpty())
        return word.category.section(u'/', -1);
    return word.kind == Words::Kind::Variable ? u"Variables"_s : u"Other"_s;
}

void Vocabulary::replace(const QList<Word> &words)
{
    if (words == m_words)
        return;
    m_words = words;
    m_index.clear();
    for (qsizetype word = 0; word < m_words.size(); ++word) {
        const QStringList &names = m_words.at(word).names;
        for (qsizetype name = 0; name < names.size(); ++name)
            m_index.append({.folded = names.at(name).toCaseFolded(), .word = word, .name = name});
    }
    std::ranges::sort(m_index, {}, &IndexedName::folded);
    Q_EMIT wordsChanged();
}

QList<Suggestion> Vocabulary::suggestionsFor(const QString &typed, qsizetype most) const
{
    const QString folded = typed.toCaseFolded();
    auto first = std::ranges::lower_bound(m_index, folded, {}, &IndexedName::folded);
    QList<Match> matches;
    for (auto entry = first; entry != m_index.end() && entry->folded.startsWith(folded); ++entry) {
        const Word &word = m_words.at(entry->word);
        const QString &name = word.names.at(entry->name);
        matches.append({.word = entry->word,
                        .name = entry->name,
                        .exact = name == typed,
                        .sameCase = name.startsWith(typed),
                        .own = word.kind == Words::Kind::Variable,
                        .length = name.size(),
                        .folded = entry->folded});
    }
    std::ranges::sort(matches, {}, &Match::rank);
    QList<Suggestion> suggestions;
    QList<qsizetype> shownWords;
    for (const Match &match : std::as_const(matches)) {
        if (suggestions.size() == most)
            break;
        if (shownWords.contains(match.word))
            continue;
        shownWords.append(match.word);
        const Word &word = m_words.at(match.word);
        const QString &name = word.names.at(match.name);
        suggestions.append({.name = name,
                            .title = word.title,
                            .group = groupName(word),
                            .insertion = word.insertion(name)});
    }
    return suggestions;
}
