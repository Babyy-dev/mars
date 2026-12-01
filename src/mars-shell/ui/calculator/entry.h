#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

#include "answer.h"
#include "edits.h"
#include "key.h"
#include "matrixcells.h"
#include "shownanswer.h"
#include "textchange.h"

class Entry : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString text READ text WRITE setText NOTIFY textChanged)
    Q_PROPERTY(int selectionStart READ selectionStart WRITE setSelectionStart NOTIFY
                   selectionStartChanged)
    Q_PROPERTY(int selectionEnd READ selectionEnd WRITE setSelectionEnd NOTIFY selectionEndChanged)
    Q_PROPERTY(Answer live READ live WRITE setLive NOTIFY liveChanged)
    Q_PROPERTY(bool committed READ committed NOTIFY committedChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(bool exactLeads READ exactLeads WRITE setExactLeads NOTIFY exactLeadsChanged)
    Q_PROPERTY(QString lead READ lead NOTIFY shownChanged)
    Q_PROPERTY(QString other READ other NOTIFY shownChanged)
    Q_PROPERTY(QString full READ full NOTIFY shownChanged)
    Q_PROPERTY(QString clipboardText READ clipboardText NOTIFY shownChanged)
    Q_PROPERTY(MatrixCells grid READ grid NOTIFY gridChanged)
    Q_PROPERTY(QString echo READ echo NOTIFY echoChanged)
    Q_PROPERTY(QString ratesNote READ ratesNote NOTIFY ratesNoteChanged)
public:
    using QObject::QObject;

    const QString &text() const { return m_text; }
    void setText(const QString &text);
    int selectionStart() const { return m_selectionStart; }
    void setSelectionStart(int selectionStart);
    int selectionEnd() const { return m_selectionEnd; }
    void setSelectionEnd(int selectionEnd);
    const Answer &live() const { return m_live; }
    void setLive(const Answer &live);
    bool committed() const { return m_committed; }
    const QString &error() const { return m_error; }
    bool exactLeads() const { return m_exactLeads; }
    void setExactLeads(bool exactLeads);
    const QString &lead() const { return m_shown.lead; }
    const QString &other() const { return m_shown.other; }
    const QString &full() const { return m_shown.full; }
    const QString &clipboardText() const { return m_shown.clipboardText; }
    const MatrixCells &grid() const { return m_grid; }
    const QString &echo() const { return m_echo; }
    const QString &ratesNote() const { return m_ratesNote; }

    Q_INVOKABLE void press(const Key &key);
    Q_INVOKABLE bool typed(int key, const QString &text);
    Q_INVOKABLE void insert(const QString &text);
    Q_INVOKABLE void backspace();
    Q_INVOKABLE void paste(const QString &clipboard);
    Q_INVOKABLE void open(const QString &expression);
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void answered(const Answer &answer);
    Q_INVOKABLE void renewed(const Answer &answer);
    Q_INVOKABLE QString valueToStore() const;
    Q_INVOKABLE void showRefusal(const QString &reason);

Q_SIGNALS:
    void textChanged();
    void selectionStartChanged();
    void selectionEndChanged();
    void liveChanged();
    void committedChanged();
    void errorChanged();
    void exactLeadsChanged();
    void shownChanged();
    void gridChanged();
    void echoChanged();
    void ratesNoteChanged();
    void changeAsked(const TextChange &change);
    void evaluateAsked(const QString &expression);
    void commitAsked(const QString &expression);
    void cancelAsked();
    void storeAsked();
    void matrixAsked();
    void memoryChangeAsked(const QString &expression, bool adding);
    void refused();
    void landed();

private:
    TextField field() const;
    void commit();
    void clear();
    void moveToBlank(bool forward);
    void setLanded(const Answer &answer);
    void setCommitted(bool committed);
    void setError(const QString &error);
    void updateShown();
    void setRatesNote(const QString &ratesNote);
    void askMemoryChange(bool adding);

    QString m_text;
    int m_selectionStart = 0;
    int m_selectionEnd = 0;
    Answer m_live;
    bool m_committed = false;
    QString m_pending;
    QString m_result;
    QString m_exact;
    MatrixCells m_landedGrid;
    QString m_landedEcho;
    QDate m_landedRates;
    QString m_error;
    bool m_exactLeads = true;
    ShownAnswer m_shown;
    MatrixCells m_grid;
    QString m_echo;
    QString m_ratesNote;
};
