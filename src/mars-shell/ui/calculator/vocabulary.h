#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

#include "suggestion.h"
#include "words.h"

QString groupName(const Word &word);

class Vocabulary : public QObject
{
    Q_OBJECT
    QML_ANONYMOUS
public:
    using QObject::QObject;

    const QList<Word> &words() const { return m_words; }
    void replace(const QList<Word> &words);
    QList<Suggestion> suggestionsFor(const QString &typed, qsizetype most) const;

Q_SIGNALS:
    void wordsChanged();

private:
    struct IndexedName
    {
        QString folded;
        qsizetype word = 0;
        qsizetype name = 0;
    };

    QList<Word> m_words;
    QList<IndexedName> m_index;
};
