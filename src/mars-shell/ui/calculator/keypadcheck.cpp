#include <QSignalSpy>
#include <QTest>
#include <chrono>

#include "keypad.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;

namespace {

constexpr std::chrono::milliseconds kAlwaysDouble = 1h;
constexpr std::chrono::milliseconds kNeverDouble = 0ms;
const QSizeF kStackedWindow(400, 660);
const QSizeF kSideWindow(800, 500);
const QSizeF kBoardWindow(1200, 800);

Key keyNamed(const QList<KeyBlock> &blocks, const QString &name)
{
    for (const KeyBlock &block : blocks)
        for (const Key &key : block.keys)
            if (key.name == name)
                return key;
    return {};
}

}

class KeypadCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void init();
    void cleanup();
    void keysFollowTheKeypad();
    void arrangementFollowsTheWindow();
    void secondFunctionsShowOnlyBehindShift();
    void shiftIsOneShot();
    void doublePressLocksShift();
    void slowSecondPressReleasesShift();
    void longPressGivesTheSecondFunction();
    void keyWithoutSecondFunctionSpendsShift();
    void lockedShiftSurvivesAKeyWithoutASecondFunction();
    void thirdQuickPressReleasesTheLock();
    void shiftKeyChoosesNothing();
    void shiftWorksSideBySide();
    void shiftSpentOnTheBoardGivesTheFirstFunction();
    void pressesWithAKeyBetweenAreNotADoublePress();
    void longPressOnLockedShiftKeepsTheLock();
    void longPressOnAKeyWithoutASecondFunctionGivesItsOwn();
    void fullBoardHasNoSecondFunctions();
    void simpleKeypadHasNoSecondFunctions();
    void switchingKeypadReleasesShift();
    void typedCharactersLightTheirKeys_data();
    void typedCharactersLightTheirKeys();
    void heldKeysStayLitUntilReleased();

private:
    Key key(const QString &name) const;
    QString struck(const QString &name, bool held);

    std::unique_ptr<Keypad> m_keypad;
};

void KeypadCheck::init()
{
    m_keypad = std::make_unique<Keypad>();
    m_keypad->setWindowSize(kStackedWindow);
    m_keypad->setDoublePressInterval(int(kNeverDouble.count()));
}

void KeypadCheck::cleanup()
{
    m_keypad.reset();
}

Key KeypadCheck::key(const QString &name) const
{
    return keyNamed(QList<KeyBlock>{m_keypad->functions(), m_keypad->pad()} + m_keypad->groups(),
                    name);
}

QString KeypadCheck::struck(const QString &name, bool held)
{
    QSignalSpy chosen(m_keypad.get(), &Keypad::chosen);
    m_keypad->strike(key(name), held);
    if (chosen.size() != 1)
        return u"chose %1 keys"_s.arg(chosen.size());
    return chosen.first().first().value<Key>().insert;
}

void KeypadCheck::keysFollowTheKeypad()
{
    QCOMPARE(m_keypad->functions().columns, 5);
    QCOMPARE(m_keypad->functions().keys.first().label, u"⇧"_s);
    QCOMPARE(m_keypad->pad().keys.last().label, u"="_s);
    QSignalSpy changed(m_keypad.get(), &Keypad::scientificChanged);
    m_keypad->setScientific(false);
    QCOMPARE(changed.size(), 1);
    QCOMPARE(m_keypad->functions().columns, 4);
    QCOMPARE(m_keypad->functions().keys.first().label, u"("_s);
    QCOMPARE(m_keypad->pad().keys.first().label, u"AC"_s);
    m_keypad->setScientific(false);
    QCOMPARE(changed.size(), 1);
}

void KeypadCheck::arrangementFollowsTheWindow()
{
    QCOMPARE(m_keypad->arrangement(), Keypad::Stacked);
    QSignalSpy changed(m_keypad.get(), &Keypad::arrangementChanged);
    m_keypad->setWindowSize(kSideWindow);
    QCOMPARE(m_keypad->arrangement(), Keypad::SideBySide);
    m_keypad->setWindowSize(kBoardWindow);
    QCOMPARE(m_keypad->arrangement(), Keypad::FullBoard);
    m_keypad->setWindowSize(kBoardWindow + QSizeF(10, 10));
    QCOMPARE(changed.size(), 2);
}

void KeypadCheck::secondFunctionsShowOnlyBehindShift()
{
    QVERIFY(m_keypad->secondsShown());
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"sin"_s, false), u"sin("_s);
}

void KeypadCheck::shiftIsOneShot()
{
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Once);
    QCOMPARE(struck(u"sin"_s, false), u"asin("_s);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"sin"_s, false), u"sin("_s);
}

void KeypadCheck::doublePressLocksShift()
{
    m_keypad->setDoublePressInterval(int(kAlwaysDouble.count()));
    QSignalSpy chosen(m_keypad.get(), &Keypad::chosen);
    m_keypad->strike(key(u"shift"_s), false);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(chosen.size(), 0);
    QCOMPARE(m_keypad->shift(), Keypad::Locked);
    QCOMPARE(struck(u"sq"_s, false), u"^3"_s);
    QCOMPARE(struck(u"log"_s, false), u"10^("_s);
    QCOMPARE(m_keypad->shift(), Keypad::Locked);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"log"_s, false), u"log("_s);
}

void KeypadCheck::slowSecondPressReleasesShift()
{
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Once);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
}

void KeypadCheck::longPressGivesTheSecondFunction()
{
    QCOMPARE(struck(u"int"_s, true), u"diff(▢; x)"_s);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"int"_s, false), u"integrate(▢; ▢; ▢)"_s);
}

void KeypadCheck::keyWithoutSecondFunctionSpendsShift()
{
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(struck(u"d7"_s, false), u"7"_s);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"pi"_s, false), u"π"_s);
}

void KeypadCheck::lockedShiftSurvivesAKeyWithoutASecondFunction()
{
    m_keypad->setDoublePressInterval(int(kAlwaysDouble.count()));
    m_keypad->strike(key(u"shift"_s), false);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(struck(u"d7"_s, false), u"7"_s);
    QCOMPARE(m_keypad->shift(), Keypad::Locked);
    QCOMPARE(struck(u"mod"_s, false), u"gcd(▢; ▢)"_s);
}

void KeypadCheck::thirdQuickPressReleasesTheLock()
{
    m_keypad->setDoublePressInterval(int(kAlwaysDouble.count()));
    for (int press = 0; press < 3; ++press)
        m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    QCOMPARE(struck(u"sin"_s, false), u"sin("_s);
}

void KeypadCheck::shiftKeyChoosesNothing()
{
    QSignalSpy chosen(m_keypad.get(), &Keypad::chosen);
    m_keypad->strike(key(u"shift"_s), false);
    m_keypad->strike(key(u"shift"_s), true);
    QCOMPARE(chosen.size(), 0);
}

void KeypadCheck::shiftWorksSideBySide()
{
    m_keypad->setWindowSize(kSideWindow);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(struck(u"ln"_s, false), u"e^("_s);
    QCOMPARE(struck(u"ln"_s, false), u"ln("_s);
    QCOMPARE(struck(u"neg"_s, true), u"%"_s);
}

void KeypadCheck::shiftSpentOnTheBoardGivesTheFirstFunction()
{
    m_keypad->strike(key(u"shift"_s), false);
    m_keypad->setWindowSize(kBoardWindow);
    QCOMPARE(struck(u"sin"_s, false), u"sin("_s);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
}

void KeypadCheck::pressesWithAKeyBetweenAreNotADoublePress()
{
    m_keypad->setDoublePressInterval(int(kAlwaysDouble.count()));
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(struck(u"sin"_s, false), u"asin("_s);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Once);
}

void KeypadCheck::longPressOnLockedShiftKeepsTheLock()
{
    m_keypad->setDoublePressInterval(int(kAlwaysDouble.count()));
    m_keypad->strike(key(u"shift"_s), false);
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(struck(u"cos"_s, true), u"acos("_s);
    QCOMPARE(m_keypad->shift(), Keypad::Locked);
}

void KeypadCheck::longPressOnAKeyWithoutASecondFunctionGivesItsOwn()
{
    QCOMPARE(struck(u"d5"_s, true), u"5"_s);
    QCOMPARE(struck(u"lp"_s, true), u"("_s);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
}

void KeypadCheck::fullBoardHasNoSecondFunctions()
{
    QSignalSpy shown(m_keypad.get(), &Keypad::secondsShownChanged);
    m_keypad->setWindowSize(kBoardWindow);
    QCOMPARE(shown.size(), 1);
    QVERIFY(!m_keypad->secondsShown());
    QCOMPARE(struck(u"sin"_s, true), u"sin("_s);
    QCOMPARE(struck(u"asin"_s, false), u"asin("_s);
    m_keypad->setWindowSize(kSideWindow);
    QVERIFY(m_keypad->secondsShown());
    QCOMPARE(shown.size(), 2);
}

void KeypadCheck::simpleKeypadHasNoSecondFunctions()
{
    m_keypad->setScientific(false);
    QVERIFY(!m_keypad->secondsShown());
    QCOMPARE(struck(u"sq"_s, true), u"^2"_s);
    QCOMPARE(struck(u"sqrt"_s, false), u"√("_s);
}

void KeypadCheck::switchingKeypadReleasesShift()
{
    m_keypad->strike(key(u"shift"_s), false);
    QCOMPARE(m_keypad->shift(), Keypad::Once);
    m_keypad->setScientific(false);
    QCOMPARE(m_keypad->shift(), Keypad::Off);
    m_keypad->setScientific(true);
    QCOMPARE(struck(u"sin"_s, false), u"sin("_s);
}

void KeypadCheck::typedCharactersLightTheirKeys_data()
{
    QTest::addColumn<int>("qtKey");
    QTest::addColumn<QString>("text");
    QTest::addColumn<QString>("lit");

    QTest::newRow("digit") << int(Qt::Key_7) << u"7"_s << u"d7"_s;
    QTest::newRow("point") << int(Qt::Key_Period) << u"."_s << u"dot"_s;
    QTest::newRow("plus") << int(Qt::Key_Plus) << u"+"_s << u"add"_s;
    QTest::newRow("hyphen is minus") << int(Qt::Key_Minus) << u"-"_s << u"sub"_s;
    QTest::newRow("asterisk is times") << int(Qt::Key_Asterisk) << u"*"_s << u"mul"_s;
    QTest::newRow("slash is divide") << int(Qt::Key_Slash) << u"/"_s << u"div"_s;
    QTest::newRow("caret is power") << int(Qt::Key_AsciiCircum) << u"^"_s << u"pow"_s;
    QTest::newRow("bang is factorial") << int(Qt::Key_Exclam) << u"!"_s << u"fact"_s;
    QTest::newRow("percent") << int(Qt::Key_Percent) << u"%"_s << u"pct"_s;
    QTest::newRow("zero") << int(Qt::Key_0) << u"0"_s << u"d0"_s;
    QTest::newRow("nine") << int(Qt::Key_9) << u"9"_s << u"d9"_s;
    QTest::newRow("brackets") << int(Qt::Key_ParenLeft) << u"("_s << u"lp"_s;
    QTest::newRow("closing bracket") << int(Qt::Key_ParenRight) << u")"_s << u"rp"_s;
    QTest::newRow("equals sign") << int(Qt::Key_Equal) << u"="_s << u"eq"_s;
    QTest::newRow("Enter") << int(Qt::Key_Return) << u"\r"_s << u"eq"_s;
    QTest::newRow("keypad Enter") << int(Qt::Key_Enter) << u"\r"_s << u"eq"_s;
    QTest::newRow("Esc is AC") << int(Qt::Key_Escape) << u"\x1b"_s << u"ac"_s;
    QTest::newRow("Backspace") << int(Qt::Key_Backspace) << u"\b"_s << u"back"_s;
    QTest::newRow("letter has no key") << int(Qt::Key_S) << u"s"_s << QString();
    QTest::newRow("arrow has no key") << int(Qt::Key_Left) << QString() << QString();
}

void KeypadCheck::typedCharactersLightTheirKeys()
{
    QFETCH(int, qtKey);
    QFETCH(QString, text);
    QFETCH(QString, lit);
    m_keypad->light(qtKey, text);
    QCOMPARE(m_keypad->lit(), lit.isEmpty() ? QStringList() : QStringList{lit});
    m_keypad->unlight(qtKey, text);
    QCOMPARE(m_keypad->lit(), QStringList());
}

void KeypadCheck::heldKeysStayLitUntilReleased()
{
    QSignalSpy changed(m_keypad.get(), &Keypad::litChanged);
    m_keypad->light(Qt::Key_1, u"1"_s);
    m_keypad->light(Qt::Key_1, u"1"_s);
    m_keypad->light(Qt::Key_Plus, u"+"_s);
    QCOMPARE(m_keypad->lit(), QStringList({u"d1"_s, u"add"_s}));
    QCOMPARE(changed.size(), 2);
    m_keypad->unlight(Qt::Key_1, u"1"_s);
    QCOMPARE(m_keypad->lit(), QStringList({u"add"_s}));
}

std::unique_ptr<QObject> keypadCheck()
{
    return std::make_unique<KeypadCheck>();
}

#include "keypadcheck.moc"
