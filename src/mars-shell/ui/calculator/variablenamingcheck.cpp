#include <QSignalSpy>
#include <QTest>

#include "variablenaming.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

QStringList drawn(const QList<NameLetter> &letters)
{
    QStringList shown;
    for (const NameLetter &letter : letters)
        shown << (letter.taken ? letter.letter + u"*"_s : letter.letter);
    return shown;
}

}

class VariableNamingCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void matrixNameIsTheFirstFreeCapital_data();
    void matrixNameIsTheFirstFreeCapital();
    void ownLettersShowAsTakenAmongTheFreeOnes();
    void longerNamesAreNotLetters();
    void matrixNameChangesOnlyWhenItsLetterDoes();
};

void VariableNamingCheck::matrixNameIsTheFirstFreeCapital_data()
{
    QTest::addColumn<QStringList>("freeLetters");
    QTest::addColumn<QString>("name");

    QTest::newRow("first capital") << QStringList{u"E"_s, u"I"_s, u"x"_s} << u"E"_s;
    QTest::newRow("memory is skipped") << QStringList{u"M"_s, u"O"_s} << u"O"_s;
    QTest::newRow("lower case comes after every capital")
        << QStringList{u"a"_s, u"b"_s, u"Q"_s} << u"Q"_s;
    QTest::newRow("only lower case") << QStringList{u"a"_s, u"b"_s} << QString();
    QTest::newRow("only memory") << QStringList{u"M"_s} << QString();
    QTest::newRow("nothing free") << QStringList{} << QString();
}

void VariableNamingCheck::matrixNameIsTheFirstFreeCapital()
{
    QFETCH(QStringList, freeLetters);
    QFETCH(QString, name);
    QCOMPARE(nextMatrixName(freeLetters), name);
}

void VariableNamingCheck::ownLettersShowAsTakenAmongTheFreeOnes()
{
    const QList<NameLetter> letters = lettersToStoreIn(
        {u"E"_s, u"Q"_s, u"x"_s}, {u"rate"_s, u"y"_s, u"A"_s, u"M"_s});
    QCOMPARE(drawn(letters),
             (QStringList{u"A*"_s, u"E"_s, u"M*"_s, u"Q"_s, u"x"_s, u"y*"_s}));
}

void VariableNamingCheck::longerNamesAreNotLetters()
{
    const QList<NameLetter> letters = lettersToStoreIn({u"Z"_s}, {u"ab"_s, u"r2"_s, u"_"_s});
    QCOMPARE(drawn(letters), QStringList{u"Z"_s});
}

void VariableNamingCheck::matrixNameChangesOnlyWhenItsLetterDoes()
{
    VariableNaming naming;
    naming.setFreeLetters({u"E"_s, u"I"_s});
    QSignalSpy renamed(&naming, &VariableNaming::matrixNameChanged);
    QSignalSpy relettered(&naming, &VariableNaming::lettersChanged);
    naming.setFreeLetters({u"E"_s, u"I"_s, u"x"_s});
    QCOMPARE(renamed.size(), 0);
    QCOMPARE(relettered.size(), 1);
    naming.setFreeLetters({u"I"_s, u"x"_s});
    QCOMPARE(naming.matrixName(), u"I"_s);
    QCOMPARE(renamed.size(), 1);
}

std::unique_ptr<QObject> variableNamingCheck()
{
    return std::make_unique<VariableNamingCheck>();
}

#include "variablenamingcheck.moc"
