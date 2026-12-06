#include "entry.h"

#include <QHash>

#include "ratesnote.h"

using namespace Qt::StringLiterals;

namespace {

const QHash<QString, QString> kTypedSymbols = {
    {u"*"_s, u"×"_s}, {u"/"_s, u"÷"_s}, {u"-"_s, u"−"_s}, {u"+"_s, u"+"_s}, {u"^"_s, u"^"_s}};

MatrixCells cellsOf(const Answer &answer)
{
    return {.rows = answer.rows, .columns = answer.columns, .cells = answer.cells};
}

}

void Entry::setText(const QString &text)
{
    if (text == m_text)
        return;
    m_text = text;
    Q_EMIT textChanged();
    m_pending.clear();
    setCommitted(false);
    setError({});
    setExactLeads(true);
    updateShown();
    Q_EMIT evaluateAsked(m_text);
}

void Entry::setSelectionStart(int selectionStart)
{
    if (selectionStart == m_selectionStart)
        return;
    m_selectionStart = selectionStart;
    Q_EMIT selectionStartChanged();
}

void Entry::setSelectionEnd(int selectionEnd)
{
    if (selectionEnd == m_selectionEnd)
        return;
    m_selectionEnd = selectionEnd;
    Q_EMIT selectionEndChanged();
}

void Entry::setLive(const Answer &live)
{
    if (live == m_live)
        return;
    m_live = live;
    Q_EMIT liveChanged();
    if (m_committed && m_live.expression == kAnswerName) {
        m_result = m_live.result;
        m_exact = m_live.exact;
        m_landedGrid = cellsOf(m_live);
    }
    updateShown();
}

void Entry::setExactLeads(bool exactLeads)
{
    if (exactLeads == m_exactLeads)
        return;
    m_exactLeads = exactLeads;
    Q_EMIT exactLeadsChanged();
    updateShown();
}

void Entry::press(const Key &key)
{
    switch (key.command) {
    case KeyCommand::Insert:
        insert(key.insert);
        return;
    case KeyCommand::MatrixFunction:
        Q_EMIT changeAsked(
            matrixFunctionApplied(field(), key.insert, m_committed, m_landedGrid.shown()));
        return;
    case KeyCommand::Equals:
        commit();
        return;
    case KeyCommand::Clear:
        clear();
        return;
    case KeyCommand::Backspace:
        backspace();
        return;
    case KeyCommand::Negate:
        Q_EMIT changeAsked(signFlip(field(), m_committed));
        return;
    case KeyCommand::Matrix:
        Q_EMIT matrixAsked();
        return;
    case KeyCommand::Store:
        Q_EMIT storeAsked();
        return;
    case KeyCommand::MemoryAdd:
        askMemoryChange(true);
        return;
    case KeyCommand::MemorySubtract:
        askMemoryChange(false);
        return;
    case KeyCommand::Shift:
        return;
    }
}

bool Entry::typed(int key, const QString &text)
{
    switch (key) {
    case Qt::Key_Return:
    case Qt::Key_Enter:
        commit();
        return true;
    case Qt::Key_Escape:
        clear();
        return true;
    case Qt::Key_Tab:
        moveToBlank(true);
        return true;
    case Qt::Key_Backtab:
        moveToBlank(false);
        return true;
    default:
        break;
    }
    const QString symbol = kTypedSymbols.value(text);
    if (!symbol.isEmpty()) {
        insert(symbol);
        return true;
    }
    if (m_committed && text.size() == 1 && text.front().isPrint()) {
        insert(text);
        return true;
    }
    return false;
}

void Entry::insert(const QString &text)
{
    Q_EMIT changeAsked(insertion(field(), text, m_committed));
}

void Entry::backspace()
{
    if (const std::optional<TextChange> deletion = backspaceDeletion(field()))
        Q_EMIT changeAsked(*deletion);
}

void Entry::paste(const QString &clipboard)
{
    insert(pastable(clipboard));
}

void Entry::open(const QString &expression)
{
    Q_EMIT cancelAsked();
    Q_EMIT changeAsked(rewriting(field(), pastable(expression)));
}

void Entry::refresh()
{
    Q_EMIT evaluateAsked(m_committed ? kAnswerName : m_text);
}

void Entry::answered(const Answer &answer)
{
    if (m_pending.isEmpty() || answer.expression != m_pending)
        return;
    m_pending.clear();
    if (!answer.error.isEmpty()) {
        setError(answer.error);
        if (answer.errorPosition >= 0)
            Q_EMIT changeAsked(caretMove(answer.errorPosition));
        Q_EMIT refused();
        return;
    }
    setLanded(answer);
    setCommitted(true);
    updateShown();
    Q_EMIT landed();
}

void Entry::renewed(const Answer &answer)
{
    if (!m_committed || answer.expression != m_text)
        return;
    setLanded(answer);
    updateShown();
}

QString Entry::valueToStore() const
{
    return ::valueToStore(field(), m_committed);
}

void Entry::showRefusal(const QString &reason)
{
    setError(reason);
    Q_EMIT refused();
}

TextField Entry::field() const
{
    return {.text = m_text, .selectionStart = m_selectionStart, .selectionEnd = m_selectionEnd};
}

void Entry::commit()
{
    if (m_committed || m_text.trimmed().isEmpty())
        return;
    m_pending = m_text;
    Q_EMIT commitAsked(m_pending);
}

void Entry::clear()
{
    Q_EMIT cancelAsked();
    if (!m_text.isEmpty())
        Q_EMIT changeAsked(clearing(field()));
}

void Entry::moveToBlank(bool forward)
{
    if (const std::optional<TextChange> selection = blankSelection(field(), forward))
        Q_EMIT changeAsked(*selection);
}

void Entry::askMemoryChange(bool adding)
{
    if (!m_committed && m_text.trimmed().isEmpty())
        return;
    Q_EMIT memoryChangeAsked(valueToStore(), adding);
}

void Entry::setLanded(const Answer &answer)
{
    m_result = answer.result;
    m_exact = answer.exact;
    m_landedGrid = cellsOf(answer);
    m_landedEcho = answer.tex;
    m_landedRates = answer.ratesDate;
}

void Entry::setCommitted(bool committed)
{
    if (committed == m_committed)
        return;
    m_committed = committed;
    Q_EMIT committedChanged();
}

void Entry::setError(const QString &error)
{
    if (error == m_error)
        return;
    m_error = error;
    Q_EMIT errorChanged();
}

void Entry::updateShown()
{
    const bool liveShown = !m_committed && m_live.expression == m_text;
    ShownAnswer shown;
    MatrixCells grid;
    QString echo;
    if (m_committed) {
        shown = shownAnswer(m_result, m_exact, m_exactLeads);
        grid = m_landedGrid;
        echo = m_landedEcho;
    } else if (liveShown) {
        shown = shownAnswer(m_live.result, m_live.exact, m_exactLeads);
        grid = cellsOf(m_live);
        echo = m_live.tex;
    }
    setRatesNote(::ratesNote(m_committed ? m_landedRates : liveShown ? m_live.ratesDate : QDate(),
                             QDate::currentDate()));
    if (grid != m_grid) {
        m_grid = grid;
        Q_EMIT gridChanged();
    }
    if (echo != m_echo) {
        m_echo = echo;
        Q_EMIT echoChanged();
    }
    if (shown == m_shown)
        return;
    m_shown = shown;
    Q_EMIT shownChanged();
}

void Entry::setRatesNote(const QString &ratesNote)
{
    if (ratesNote == m_ratesNote)
        return;
    m_ratesNote = ratesNote;
    Q_EMIT ratesNoteChanged();
}
