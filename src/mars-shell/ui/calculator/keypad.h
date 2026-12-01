#pragma once

#include <QElapsedTimer>
#include <QList>
#include <QObject>
#include <QSizeF>
#include <QStringList>
#include <QtQml/qqmlregistration.h>
#include <chrono>

#include "keyblock.h"

class Keypad : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool scientific READ scientific WRITE setScientific NOTIFY scientificChanged FINAL)
    Q_PROPERTY(QSizeF windowSize READ windowSize WRITE setWindowSize NOTIFY windowSizeChanged FINAL)
    Q_PROPERTY(int doublePressInterval READ doublePressInterval WRITE setDoublePressInterval NOTIFY
                   doublePressIntervalChanged REQUIRED FINAL)
    Q_PROPERTY(Arrangement arrangement READ arrangement NOTIFY arrangementChanged FINAL)
    Q_PROPERTY(bool secondsShown READ secondsShown NOTIFY secondsShownChanged FINAL)
    Q_PROPERTY(KeyBlock functions READ functions NOTIFY scientificChanged FINAL)
    Q_PROPERTY(KeyBlock pad READ pad NOTIFY scientificChanged FINAL)
    Q_PROPERTY(QList<KeyBlock> groups READ groups CONSTANT FINAL)
    Q_PROPERTY(Shift shift READ shift NOTIFY shiftChanged FINAL)
    Q_PROPERTY(QStringList lit READ lit NOTIFY litChanged FINAL)
public:
    enum Arrangement { Stacked, SideBySide, FullBoard };
    Q_ENUM(Arrangement)
    enum Shift { Off, Once, Locked };
    Q_ENUM(Shift)

    using QObject::QObject;

    bool scientific() const { return m_scientific; }
    void setScientific(bool scientific);
    QSizeF windowSize() const { return m_windowSize; }
    void setWindowSize(QSizeF windowSize);
    int doublePressInterval() const { return int(m_doublePressInterval.count()); }
    void setDoublePressInterval(int milliseconds);
    Arrangement arrangement() const { return m_arrangement; }
    bool secondsShown() const;
    const KeyBlock &functions() const;
    const KeyBlock &pad() const;
    const QList<KeyBlock> &groups() const;
    Shift shift() const { return m_shift; }
    const QStringList &lit() const { return m_lit; }

    Q_INVOKABLE void strike(const Key &key, bool held);
    Q_INVOKABLE void light(int key, const QString &text);
    Q_INVOKABLE void unlight(int key, const QString &text);

Q_SIGNALS:
    void scientificChanged();
    void windowSizeChanged();
    void doublePressIntervalChanged();
    void arrangementChanged();
    void secondsShownChanged();
    void shiftChanged();
    void litChanged();
    void chosen(const Key &key);

private:
    void pressShift();
    void setShift(Shift shift);
    void setArrangement(Arrangement arrangement);
    void setLit(const QStringList &lit);

    bool m_scientific = true;
    QSizeF m_windowSize;
    std::chrono::milliseconds m_doublePressInterval{0};
    Arrangement m_arrangement = Stacked;
    Shift m_shift = Off;
    QElapsedTimer m_sinceShiftPressed;
    QStringList m_lit;
};
