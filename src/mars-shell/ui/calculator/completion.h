#pragma once

#include <QList>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QtQml/qqmlregistration.h>

#include "suggestion.h"
#include "textchange.h"
#include "vocabulary.h"

class Completion : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(Vocabulary *vocabulary READ vocabulary WRITE setVocabulary NOTIFY vocabularyChanged
                   FINAL)
    Q_PROPERTY(QString text READ text WRITE setText NOTIFY textChanged FINAL)
    Q_PROPERTY(int caret READ caret WRITE setCaret NOTIFY caretChanged FINAL)
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged FINAL)
    Q_PROPERTY(QList<Suggestion> suggestions READ suggestions NOTIFY suggestionsChanged FINAL)
    Q_PROPERTY(int chosen READ chosen NOTIFY chosenChanged FINAL)
public:
    static constexpr qsizetype kMostShown = 6;
    static constexpr qsizetype kLeastTyped = 2;

    using QObject::QObject;

    Vocabulary *vocabulary() const { return m_vocabulary; }
    void setVocabulary(Vocabulary *vocabulary);
    const QString &text() const { return m_text; }
    void setText(const QString &text);
    int caret() const { return m_caret; }
    void setCaret(int caret);
    bool active() const { return m_active; }
    void setActive(bool active);
    const QList<Suggestion> &suggestions() const { return m_suggestions; }
    int chosen() const { return m_chosen; }

    Q_INVOKABLE bool steer(int key);
    Q_INVOKABLE void accept(int index);

Q_SIGNALS:
    void vocabularyChanged();
    void textChanged();
    void caretChanged();
    void activeChanged();
    void suggestionsChanged();
    void chosenChanged();
    void changeAsked(const TextChange &change);

private:
    struct TypedWord
    {
        int start = 0;
        QString word;
    };

    TypedWord typedWord() const;
    void suggest();
    void setChosen(int chosen);

    QPointer<Vocabulary> m_vocabulary;
    QString m_text;
    int m_caret = 0;
    bool m_active = true;
    QString m_dismissedText;
    QList<Suggestion> m_suggestions;
    int m_chosen = 0;
};
