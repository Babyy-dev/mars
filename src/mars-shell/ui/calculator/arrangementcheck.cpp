#include <QTest>

#include "arrangement.h"
#include "windowcheck.h"

class ArrangementCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void followsTheWindowSize_data();
    void followsTheWindowSize();
};

void ArrangementCheck::followsTheWindowSize_data()
{
    QTest::addColumn<QSizeF>("window");
    QTest::addColumn<Keypad::Arrangement>("arrangement");

    QTest::newRow("default window") << QSizeF(400, 660) << Keypad::Stacked;
    QTest::newRow("smallest window") << QSizeF(300, 440) << Keypad::Stacked;
    QTest::newRow("tall and wide") << QSizeF(700, 900) << Keypad::Stacked;
    QTest::newRow("wide but narrower than 600") << QSizeF(599, 300) << Keypad::Stacked;
    QTest::newRow("600 wide, just wider than 1.02 h") << QSizeF(600, 588) << Keypad::SideBySide;
    QTest::newRow("600 wide, just under 1.02 h") << QSizeF(600, 589) << Keypad::Stacked;
    QTest::newRow("exactly 1.02 h is not wider") << QSizeF(612, 600) << Keypad::Stacked;
    QTest::newRow("613 wide, wider than 1.02 h") << QSizeF(613, 600) << Keypad::SideBySide;
    QTest::newRow("611 wide, narrower than 1.02 h") << QSizeF(611, 600) << Keypad::Stacked;
    QTest::newRow("exactly 600 wide and short") << QSizeF(600, 300) << Keypad::SideBySide;
    QTest::newRow("600 square") << QSizeF(600, 600) << Keypad::Stacked;
    QTest::newRow("landscape") << QSizeF(800, 500) << Keypad::SideBySide;
    QTest::newRow("wide enough for the board but too short") << QSizeF(1000, 539)
                                                             << Keypad::SideBySide;
    QTest::newRow("tall and one short of board width") << QSizeF(879, 900) << Keypad::Stacked;
    QTest::newRow("board width and tall") << QSizeF(880, 1000) << Keypad::FullBoard;
    QTest::newRow("portrait") << QSizeF(540, 880) << Keypad::Stacked;
    QTest::newRow("board corner") << QSizeF(880, 540) << Keypad::FullBoard;
    QTest::newRow("one short of board width") << QSizeF(879, 540) << Keypad::SideBySide;
    QTest::newRow("one short of board height") << QSizeF(880, 539) << Keypad::SideBySide;
    QTest::newRow("full screen") << QSizeF(1920, 1080) << Keypad::FullBoard;
    QTest::newRow("large and tall") << QSizeF(900, 1200) << Keypad::FullBoard;
}

void ArrangementCheck::followsTheWindowSize()
{
    QFETCH(QSizeF, window);
    QFETCH(Keypad::Arrangement, arrangement);
    QCOMPARE(arrangementFor(window), arrangement);
}

std::unique_ptr<QObject> arrangementCheck()
{
    return std::make_unique<ArrangementCheck>();
}

#include "arrangementcheck.moc"
