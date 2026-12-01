#include "keypad.h"

#include "arrangement.h"
#include "keytable.h"
#include "typedkeys.h"

void Keypad::setScientific(bool scientific)
{
    if (scientific == m_scientific)
        return;
    const bool secondsWereShown = secondsShown();
    m_scientific = scientific;
    Q_EMIT scientificChanged();
    setShift(Off);
    if (secondsShown() != secondsWereShown)
        Q_EMIT secondsShownChanged();
}

void Keypad::setWindowSize(QSizeF windowSize)
{
    if (windowSize == m_windowSize)
        return;
    m_windowSize = windowSize;
    Q_EMIT windowSizeChanged();
    setArrangement(arrangementFor(windowSize));
}

void Keypad::setDoublePressInterval(int milliseconds)
{
    if (milliseconds == doublePressInterval())
        return;
    m_doublePressInterval = std::chrono::milliseconds(milliseconds);
    Q_EMIT doublePressIntervalChanged();
}

void Keypad::setArrangement(Arrangement arrangement)
{
    if (arrangement == m_arrangement)
        return;
    const bool secondsWereShown = secondsShown();
    m_arrangement = arrangement;
    Q_EMIT arrangementChanged();
    if (secondsShown() != secondsWereShown)
        Q_EMIT secondsShownChanged();
}

bool Keypad::secondsShown() const
{
    return m_scientific && m_arrangement != FullBoard;
}

const KeyBlock &Keypad::functions() const
{
    return m_scientific ? scientificFunctions() : simpleFunctions();
}

const KeyBlock &Keypad::pad() const
{
    return m_scientific ? scientificPad() : simplePad();
}

const QList<KeyBlock> &Keypad::groups() const
{
    return boardGroups();
}

void Keypad::strike(const Key &key, bool held)
{
    if (key.isShift()) {
        pressShift();
        return;
    }
    m_sinceShiftPressed.invalidate();
    const bool secondChosen = key.hasSecondFunction() && secondsShown() && (held || m_shift != Off);
    if (m_shift == Once)
        setShift(Off);
    Q_EMIT chosen(secondChosen ? key.secondFunction() : key);
}

void Keypad::pressShift()
{
    const bool doubled = m_sinceShiftPressed.isValid()
                         && m_sinceShiftPressed.durationElapsed() < m_doublePressInterval;
    m_sinceShiftPressed.start();
    if (doubled && m_shift != Locked)
        setShift(Locked);
    else
        setShift(m_shift == Off ? Once : Off);
}

void Keypad::setShift(Shift shift)
{
    if (shift == m_shift)
        return;
    m_shift = shift;
    Q_EMIT shiftChanged();
}

void Keypad::light(int key, const QString &text)
{
    const QString name = keyNameTyped(key, text);
    if (name.isEmpty() || m_lit.contains(name))
        return;
    setLit(m_lit + QStringList{name});
}

void Keypad::unlight(int key, const QString &text)
{
    const QString name = keyNameTyped(key, text);
    if (!m_lit.contains(name))
        return;
    QStringList stillLit = m_lit;
    stillLit.removeAll(name);
    setLit(stillLit);
}

void Keypad::setLit(const QStringList &lit)
{
    m_lit = lit;
    Q_EMIT litChanged();
}
