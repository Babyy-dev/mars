#include <QSignalSpy>
#include <QTest>

#include "shortnumber.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

constexpr int kWideRoom = 40;

QString narrow(QString written)
{
    return written.replace(u'_', u'\u202F');
}

const QString kTwoToTheHundred = narrow(u"1_267_650_600_228_229_401_496_703_205_376"_s);

}

class ShortNumberCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void writesTheNumberInScientificWithinTheRoom_data();
    void writesTheNumberInScientificWithinTheRoom();
    void keepsEveryDigitThereIsRoomFor();
    void neverWiderThanTheRoomWhileADigitCanGo();
    void leavesWhatIsNotAPlainNumber_data();
    void leavesWhatIsNotAPlainNumber();
    void followsTheNumberAndTheRoom();
};

void ShortNumberCheck::writesTheNumberInScientificWithinTheRoom_data()
{
    QTest::addColumn<QString>("number");
    QTest::addColumn<int>("room");
    QTest::addColumn<QString>("scientific");
    QTest::newRow("long integer rounds up") << kTwoToTheHundred << 12 << u"1.27 × 10^30"_s;
    QTest::newRow("engine's own scientific shortened")
        << narrow(u"1.267_650_600_23 × 10^30"_s) << 12 << u"1.27 × 10^30"_s;
    QTest::newRow("negative keeps its sign")
        << narrow(u"−1_180_591_620_717_411_303_424"_s) << 13 << u"−1.18 × 10^21"_s;
    QTest::newRow("thin spaces read as grouping")
        << u"0.000\u2009000\u2009000\u2009000\u2009000\u2009000\u2009015"_s << 30
        << u"1.5 × 10^−20"_s;
    QTest::newRow("small power as a superscript")
        << narrow(u"123_456_789.123"_s) << 11 << u"1.235 × 10⁸"_s;
    QTest::newRow("superscript power read back")
        << narrow(u"1.234_5 × 10⁸"_s) << 9 << u"1.2 × 10⁸"_s;
    QTest::newRow("rounding carries into the power") << narrow(u"99_999"_s) << 3 << u"10⁵"_s;
    QTest::newRow("rounding carries past the point") << narrow(u"9.999_999"_s) << 3 << u"10¹"_s;
    QTest::newRow("no power while it stays between one and ten")
        << narrow(u"3.141_592_653_589_793"_s) << 13 << narrow(u"3.141_592_654"_s);
    QTest::newRow("exact power of ten stays a power") << u"10^20"_s << 3 << u"10^20"_s;
    QTest::newRow("zero") << narrow(u"0.000_000"_s) << 3 << u"0"_s;
}

void ShortNumberCheck::writesTheNumberInScientificWithinTheRoom()
{
    QFETCH(QString, number);
    QFETCH(int, room);
    QFETCH(QString, scientific);
    QCOMPARE(scientificWithin(number, room), scientific);
}

void ShortNumberCheck::keepsEveryDigitThereIsRoomFor()
{
    QCOMPARE(scientificWithin(kTwoToTheHundred, kWideRoom),
             narrow(u"1.267_650_600_228_229_401_496_7 × 10^30"_s));
    QCOMPARE(scientificWithin(narrow(u"1_500_000"_s), kWideRoom), u"1.5 × 10⁶"_s);
}

void ShortNumberCheck::neverWiderThanTheRoomWhileADigitCanGo()
{
    for (int room = 9; room <= kWideRoom; ++room) {
        const QString shortened = scientificWithin(kTwoToTheHundred, room);
        QVERIFY2(shortened.size() <= room, qPrintable(shortened));
        QVERIFY2(scientificWithin(kTwoToTheHundred, room + 1).size() >= shortened.size(),
                 qPrintable(shortened));
    }
    QCOMPARE(scientificWithin(kTwoToTheHundred, 1), u"10^30"_s);
}

void ShortNumberCheck::leavesWhatIsNotAPlainNumber_data()
{
    QTest::addColumn<QString>("text");
    QTest::newRow("unit") << narrow(u"152.4_cm"_s);
    QTest::newRow("fraction") << u"11/12"_s;
    QTest::newRow("complex") << u"2 + 3i"_s;
    QTest::newRow("symbol") << u"x"_s;
    QTest::newRow("power of another base") << u"2^100"_s;
    QTest::newRow("unit after a power") << narrow(u"6.626 × 10^−34_J·s"_s);
    QTest::newRow("empty") << QString();
    QTest::newRow("bare sign") << u"−"_s;
}

void ShortNumberCheck::leavesWhatIsNotAPlainNumber()
{
    QFETCH(QString, text);
    QCOMPARE(scientificWithin(text, 1), QString());
}

void ShortNumberCheck::followsTheNumberAndTheRoom()
{
    ShortNumber shortNumber;
    QSignalSpy changes(&shortNumber, &ShortNumber::scientificChanged);
    shortNumber.setRoomInDigits(12);
    shortNumber.setNumber(kTwoToTheHundred);
    QCOMPARE(shortNumber.scientific(), u"1.27 × 10^30"_s);
    shortNumber.setRoomInDigits(13);
    QCOMPARE(shortNumber.scientific(), u"1.268 × 10^30"_s);
    shortNumber.setRoomInDigits(14);
    QCOMPARE(shortNumber.scientific(), u"1.268 × 10^30"_s);
    QCOMPARE(changes.size(), 2);
    shortNumber.setNumber(narrow(u"152.4_cm"_s));
    QCOMPARE(shortNumber.scientific(), QString());
    QCOMPARE(changes.size(), 3);
}

std::unique_ptr<QObject> shortNumberCheck()
{
    return std::make_unique<ShortNumberCheck>();
}

#include "shortnumbercheck.moc"
