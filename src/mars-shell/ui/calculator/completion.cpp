#include "completion.h"

#include <algorithm>

namespace {

bool inName(QChar character)
{
    return character.isLetterOrNumber() || character == u'_';
}

}

void Completion::setVocabulary(Vocabulary *vocabulary)
{
    if (vocabulary == m_vocabulary)
        return;
    if (m_vocabulary)
        disconnect(m_vocabulary, nullptr, this, nullptr);
    m_vocabulary = vocabulary;
    if (m_vocabulary)
        connect(m_vocabulary, &Vocabulary::wordsChanged, this, &Completion::suggest);
    Q_EMIT vocabularyChanged();
    suggest();
}

void Completion::setText(const QString &text)
{
    if (text == m_text)
        return;
    m_text = text;
    Q_EMIT textChanged();
    suggest();
}

void Completion::setCaret(int caret)
{
    if (caret == m_caret)
        return;
    m_caret = caret;
    Q_EMIT caretChanged();
    suggest();
}

void Completion::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    Q_EMIT activeChanged();
    suggest();
}

bool Completion::steer(int key)
{
    if (m_suggestions.isEmpty())
        return false;
    const int count = int(m_suggestions.size());
    switch (key) {
    case Qt::Key_Down:
        setChosen((m_chosen + 1) % count);
        return true;
    case Qt::Key_Up:
        setChosen((m_chosen + count - 1) % count);
        return true;
    case Qt::Key_Tab:
        accept(m_chosen);
        return true;
    case Qt::Key_Escape:
        m_dismissedText = m_text;
        suggest();
        return true;
    default:
        return false;
    }
}

void Completion::accept(int index)
{
    if (index < 0 || index >= m_suggestions.size())
        return;
    const TypedWord typed = typedWord();
    const QString &insertion = m_suggestions.at(index).insertion;
    const int caret = typed.start + int(insertion.size());
    m_dismissedText = QString(m_text).replace(typed.start, m_caret - typed.start, insertion);
    Q_EMIT changeAsked({.from = typed.start,
                        .to = m_caret,
                        .text = insertion,
                        .selectionStart = caret,
                        .selectionEnd = caret});
}

Completion::TypedWord Completion::typedWord() const
{
    if (m_caret < 0 || m_caret > m_text.size())
        return {};
    if (m_caret < m_text.size() && inName(m_text.at(m_caret)))
        return {};
    int start = m_caret;
    while (start > 0 && inName(m_text.at(start - 1)))
        --start;
    while (start < m_caret && m_text.at(start).isDigit())
        ++start;
    return {.start = start, .word = m_text.sliced(start, m_caret - start)};
}

void Completion::suggest()
{
    QList<Suggestion> suggestions;
    const TypedWord typed = typedWord();
    if (m_active && m_vocabulary && m_text != m_dismissedText &&
        typed.word.size() >= kLeastTyped) {
        suggestions = m_vocabulary->suggestionsFor(typed.word, kMostShown + 1);
        suggestions.removeIf(
            [&](const Suggestion &suggestion) { return suggestion.insertion == typed.word; });
        suggestions.resize(std::min(suggestions.size(), kMostShown));
    }
    if (suggestions == m_suggestions)
        return;
    m_suggestions = suggestions;
    Q_EMIT suggestionsChanged();
    setChosen(0);
}

void Completion::setChosen(int chosen)
{
    if (chosen == m_chosen)
        return;
    m_chosen = chosen;
    Q_EMIT chosenChanged();
}
