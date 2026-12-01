#include <QTest>

#include "shownanswer.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

const QString kDecimal = u"0.916 666 666 667"_s;
const QString kFraction = u"11/12"_s;

}

class ShownAnswerCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void resultAlone();
    void exactFormLeadsWithItsDecimal();
    void swappedDecimalLeads();
    void exactFormSameAsResultIsShownOnce();
    void nothingToShow();
    void fullFormKeepsTheGroupingAndNeverSwaps();
    void copiesWithoutGrouping();
};

void ShownAnswerCheck::resultAlone()
{
    const ShownAnswer shown = shownAnswer(u"87"_s, {}, true);
    QCOMPARE(shown.lead, u"87"_s);
    QCOMPARE(shown.other, QString());
    QCOMPARE(shown.full, u"87"_s);
    QCOMPARE(shown.clipboardText, u"87"_s);
}

void ShownAnswerCheck::exactFormLeadsWithItsDecimal()
{
    const ShownAnswer shown = shownAnswer(kDecimal, kFraction, true);
    QCOMPARE(shown.lead, kFraction);
    QCOMPARE(shown.other, kDecimal + u" ≈"_s);
    QCOMPARE(shown.full, u"11/12 ≈ "_s + kDecimal);
}

void ShownAnswerCheck::swappedDecimalLeads()
{
    const ShownAnswer shown = shownAnswer(kDecimal, kFraction, false);
    QCOMPARE(shown.lead, kDecimal);
    QCOMPARE(shown.other, u"11/12 ≈"_s);
    QCOMPARE(shown.full, u"11/12 ≈ "_s + kDecimal);
}

void ShownAnswerCheck::exactFormSameAsResultIsShownOnce()
{
    const ShownAnswer shown = shownAnswer(u"1/2"_s, u"1/2"_s, true);
    QCOMPARE(shown.lead, u"1/2"_s);
    QCOMPARE(shown.other, QString());
    QCOMPARE(shown.full, u"1/2"_s);
}

void ShownAnswerCheck::nothingToShow()
{
    QCOMPARE(shownAnswer({}, {}, true), ShownAnswer());
}

void ShownAnswerCheck::fullFormKeepsTheGroupingAndNeverSwaps()
{
    const QString grouped = u"0.916\u202F666\u202F666\u202F667"_s;
    QCOMPARE(shownAnswer(grouped, kFraction, true).full, u"11/12 ≈ "_s + grouped);
    QCOMPARE(shownAnswer(grouped, kFraction, false).full, u"11/12 ≈ "_s + grouped);
    QCOMPARE(shownAnswer(u"1\u202F234"_s, {}, false).lead, u"1\u202F234"_s);
}

void ShownAnswerCheck::copiesWithoutGrouping()
{
    QCOMPARE(shownAnswer(u"1 234 567"_s, {}, true).clipboardText, u"1234567"_s);
    QCOMPARE(shownAnswer(kDecimal, kFraction, true).clipboardText, kFraction);
    QCOMPARE(shownAnswer(kDecimal, kFraction, false).clipboardText, u"0.916666666667"_s);
    const QString engineGrouped = u"0.916\u202F666\u202F666\u202F667"_s;
    QCOMPARE(shownAnswer(engineGrouped, kFraction, false).clipboardText, u"0.916666666667"_s);
    QCOMPARE(shownAnswer(u"12\u202F345\u202F678"_s, {}, true).clipboardText, u"12345678"_s);
    QCOMPARE(shownAnswer(u"12\u2009345"_s, {}, true).clipboardText, u"12345"_s);
    QCOMPARE(shownAnswer(u"12\u00A0345"_s, {}, true).clipboardText, u"12345"_s);
}

std::unique_ptr<QObject> shownAnswerCheck()
{
    return std::make_unique<ShownAnswerCheck>();
}

#include "shownanswercheck.moc"
