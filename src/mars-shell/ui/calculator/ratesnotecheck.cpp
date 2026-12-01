#include <QLocale>
#include <QTest>

#include "entry.h"
#include "ratesnote.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

const QString kConversion = u"100 USD to INR"_s;

Answer converted(const QString &expression, const QDate &rates)
{
    return {.expression = expression, .result = u"₹9598.30"_s, .ratesDate = rates};
}

}

class RatesNoteCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void cleanupTestCase();
    void datesTheRates();
    void nothingWithoutRates();
    void entryNotesTheLiveRates();
    void entryKeepsTheCommittedRates();

private:
    QLocale m_locale;
};

void RatesNoteCheck::initTestCase()
{
    QLocale::setDefault(QLocale(QLocale::English, QLocale::UnitedKingdom));
}

void RatesNoteCheck::cleanupTestCase()
{
    QLocale::setDefault(m_locale);
}

void RatesNoteCheck::datesTheRates()
{
    const QDate today(2026, 12, 1);
    QCOMPARE(ratesNote(today, today), u"Rates from today"_s);
    QCOMPARE(ratesNote(QDate(2026, 11, 28), today), u"Rates from 28 Nov"_s);
    QCOMPARE(ratesNote(QDate(2025, 12, 31), QDate(2026, 1, 1)), u"Rates from 31 Dec 2025"_s);
}

void RatesNoteCheck::nothingWithoutRates()
{
    QCOMPARE(ratesNote(QDate(), QDate(2026, 12, 1)), QString());
}

void RatesNoteCheck::entryNotesTheLiveRates()
{
    Entry entry;
    const QDate rates = QDate::currentDate().addDays(-3);
    entry.setText(kConversion);
    entry.setLive(converted(kConversion, rates));
    QCOMPARE(entry.ratesNote(), ratesNote(rates, QDate::currentDate()));
    entry.setText(u"5 ft to cm"_s);
    QCOMPARE(entry.ratesNote(), QString());
}

void RatesNoteCheck::entryKeepsTheCommittedRates()
{
    Entry entry;
    const QDate rates = QDate::currentDate().addDays(-3);
    entry.setText(kConversion);
    QVERIFY(entry.typed(Qt::Key_Return, u"\r"_s));
    entry.answered(converted(kConversion, rates));
    QVERIFY(entry.committed());
    QCOMPARE(entry.ratesNote(), ratesNote(rates, QDate::currentDate()));
    entry.setLive({.expression = u"Ans"_s, .result = u"₹9598.30"_s});
    QCOMPARE(entry.ratesNote(), ratesNote(rates, QDate::currentDate()));
}

std::unique_ptr<QObject> ratesNoteCheck()
{
    return std::make_unique<RatesNoteCheck>();
}

#include "ratesnotecheck.moc"
