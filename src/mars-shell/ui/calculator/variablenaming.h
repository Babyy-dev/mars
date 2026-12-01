#pragma once

#include <QList>
#include <QObject>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

#include "nameletter.h"

QList<NameLetter> lettersToStoreIn(const QStringList &freeLetters,
                                   const QStringList &variableNames);
QString nextMatrixName(const QStringList &freeLetters);

class VariableNaming : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QStringList freeLetters READ freeLetters WRITE setFreeLetters NOTIFY
                   freeLettersChanged FINAL)
    Q_PROPERTY(QStringList variableNames READ variableNames WRITE setVariableNames NOTIFY
                   variableNamesChanged FINAL)
    Q_PROPERTY(QList<NameLetter> letters READ letters NOTIFY lettersChanged FINAL)
    Q_PROPERTY(QString matrixName READ matrixName NOTIFY matrixNameChanged FINAL)
public:
    using QObject::QObject;

    const QStringList &freeLetters() const { return m_freeLetters; }
    void setFreeLetters(const QStringList &freeLetters);
    const QStringList &variableNames() const { return m_variableNames; }
    void setVariableNames(const QStringList &variableNames);
    const QList<NameLetter> &letters() const { return m_letters; }
    const QString &matrixName() const { return m_matrixName; }

Q_SIGNALS:
    void freeLettersChanged();
    void variableNamesChanged();
    void lettersChanged();
    void matrixNameChanged();

private:
    void updateLetters();

    QStringList m_freeLetters;
    QStringList m_variableNames;
    QList<NameLetter> m_letters;
    QString m_matrixName;
};
