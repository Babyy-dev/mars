#include <QHash>
#include <QSet>
#include <QTest>

#include "keytable.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

const QString kBackspaceIcon = u"\U000F0B5C"_s;
const QString kMatrixIcon = u"\U000F0628"_s;

QStringList labels(const KeyBlock &block)
{
    QStringList shown;
    for (const Key &key : block.keys)
        shown << key.label;
    return shown;
}

QList<KeyBlock> everyBlock()
{
    return QList<KeyBlock>{simpleFunctions(), simplePad(), scientificFunctions(), scientificPad()}
           + boardGroups();
}

Key keyLabelled(const QString &label)
{
    for (const KeyBlock &block : everyBlock())
        for (const Key &key : block.keys)
            if (key.label == label)
                return key;
    return {};
}

Key scientificKeyLabelled(const QString &label)
{
    for (const KeyBlock &block : {scientificFunctions(), scientificPad()})
        for (const Key &key : block.keys)
            if (key.label == label)
                return key;
    return {};
}

}

class KeyTableCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void simpleStacked();
    void scientificStacked();
    void fullBoardGroups();
    void everyNamedKeyExists();
    void secondFunctions_data();
    void secondFunctions();
    void onlyTheSpecKeysHaveSecondFunctions();
    void everyInsertingKeyInsertsItsOwnText();
    void inserts_data();
    void inserts();
    void kinds();
    void storeOpensMore();
    void matrixKeysApplyToAMatrix_data();
    void matrixKeysApplyToAMatrix();
    void matrixKeysSecondFunctionAppliesToo();
};

void KeyTableCheck::simpleStacked()
{
    QCOMPARE(simpleFunctions().columns, 4);
    QCOMPARE(labels(simpleFunctions()),
             QStringList({u"("_s, u")"_s, u"√x"_s, u"x²"_s, u"M+"_s, u"M−"_s, u"MR"_s, u"x⁻¹"_s}));
    QCOMPARE(simpleFunctions().rows(), 2);
    QCOMPARE(simplePad().columns, 4);
    QCOMPARE(labels(simplePad()),
             QStringList({u"AC"_s, kBackspaceIcon, u"%"_s, u"÷"_s, u"7"_s, u"8"_s, u"9"_s, u"×"_s,
                          u"4"_s, u"5"_s, u"6"_s, u"−"_s, u"1"_s, u"2"_s, u"3"_s, u"+"_s, u"±"_s,
                          u"0"_s, u"."_s, u"="_s}));
    QCOMPARE(simplePad().rows(), 5);
}

void KeyTableCheck::scientificStacked()
{
    QCOMPARE(scientificFunctions().columns, 5);
    QCOMPARE(labels(scientificFunctions()),
             QStringList({u"⇧"_s,  u"∫"_s,   u"Σ"_s,  kMatrixIcon, u"→x"_s,  u"sin"_s, u"cos"_s,
                          u"tan"_s, u"ln"_s,  u"log"_s, u"x²"_s,     u"xʸ"_s,  u"√x"_s,  u"x⁻¹"_s,
                          u"n!"_s,  u"π"_s,   u"("_s,   u")"_s,      u"EXP"_s, u"mod"_s}));
    QCOMPARE(scientificFunctions().rows(), 4);
    QCOMPARE(scientificPad().columns, 5);
    QCOMPARE(labels(scientificPad()),
             QStringList({u"7"_s, u"8"_s, u"9"_s, kBackspaceIcon, u"AC"_s, u"4"_s, u"5"_s, u"6"_s,
                          u"×"_s, u"÷"_s, u"1"_s, u"2"_s, u"3"_s, u"+"_s, u"−"_s, u"0"_s, u"."_s,
                          u"±"_s, u"Ans"_s, u"="_s}));
    QCOMPARE(scientificPad().rows(), 4);
}

void KeyTableCheck::fullBoardGroups()
{
    const QList<KeyBlock> &groups = boardGroups();
    QCOMPARE(groups.size(), 6);
    QCOMPARE(groups[0].name, u"Trigonometry"_s);
    QCOMPARE(groups[0].columns, 3);
    QCOMPARE(labels(groups[0]), QStringList({u"sin"_s, u"cos"_s, u"tan"_s, u"sin⁻¹"_s, u"cos⁻¹"_s,
                                             u"tan⁻¹"_s, u"sinh"_s, u"cosh"_s, u"tanh"_s}));
    QCOMPARE(groups[1].name, u"Powers and logs"_s);
    QCOMPARE(groups[1].columns, 5);
    QCOMPARE(labels(groups[1]), QStringList({u"x²"_s, u"x³"_s, u"xʸ"_s, u"√x"_s, u"∛x"_s, u"ʸ√x"_s,
                                             u"ln"_s, u"log"_s, u"eˣ"_s, u"10ˣ"_s}));
    QCOMPARE(groups[2].name, u"Calculus"_s);
    QCOMPARE(groups[2].columns, 4);
    QCOMPARE(labels(groups[2]), QStringList({u"∫"_s, u"d/dx"_s, u"Σ"_s, u"Π"_s}));
    QCOMPARE(groups[3].name, u"Numbers"_s);
    QCOMPARE(groups[3].columns, 4);
    QCOMPARE(labels(groups[3]),
             QStringList({u"x⁻¹"_s, u"|x|"_s, u"n!"_s, u"nCr"_s, u"nPr"_s, u"mod"_s, u"gcd"_s,
                          u"lcm"_s, u"π"_s, u"e"_s, u"EXP"_s, u"%"_s}));
    QCOMPARE(groups[4].name, u"Matrices"_s);
    QCOMPARE(groups[4].columns, 3);
    QCOMPARE(labels(groups[4]), QStringList({kMatrixIcon, u"det"_s, u"A⁻¹"_s, u"Aᵀ"_s, u"rank"_s,
                                             u"trace"_s}));
    QCOMPARE(groups[5].name, u"Variables"_s);
    QCOMPARE(groups[5].columns, 3);
    QCOMPARE(labels(groups[5]),
             QStringList({u"→x"_s, u"M+"_s, u"M−"_s, u"MR"_s, u"("_s, u")"_s}));
}

void KeyTableCheck::everyNamedKeyExists()
{
    for (const KeyBlock &block : everyBlock())
        for (const Key &key : block.keys) {
            QVERIFY2(!key.name.isEmpty(), qPrintable(block.name));
            QVERIFY(!key.label.isEmpty());
        }
}

void KeyTableCheck::secondFunctions_data()
{
    QTest::addColumn<QString>("label");
    QTest::addColumn<QString>("secondLabel");
    QTest::addColumn<QString>("secondInsert");

    QTest::newRow("x²") << u"x²"_s << u"x³"_s << u"^3"_s;
    QTest::newRow("xʸ") << u"xʸ"_s << u"ʸ√x"_s << u"root(▢; ▢)"_s;
    QTest::newRow("√x") << u"√x"_s << u"∛x"_s << u"cbrt("_s;
    QTest::newRow("x⁻¹") << u"x⁻¹"_s << u"|x|"_s << u"abs("_s;
    QTest::newRow("n!") << u"n!"_s << u"nCr"_s << u"comb(▢; ▢)"_s;
    QTest::newRow("sin") << u"sin"_s << u"sin⁻¹"_s << u"asin("_s;
    QTest::newRow("cos") << u"cos"_s << u"cos⁻¹"_s << u"acos("_s;
    QTest::newRow("tan") << u"tan"_s << u"tan⁻¹"_s << u"atan("_s;
    QTest::newRow("ln") << u"ln"_s << u"eˣ"_s << u"e^("_s;
    QTest::newRow("log") << u"log"_s << u"10ˣ"_s << u"10^("_s;
    QTest::newRow("π") << u"π"_s << u"e"_s << u"e"_s;
    QTest::newRow("mod") << u"mod"_s << u"gcd"_s << u"gcd(▢; ▢)"_s;
    QTest::newRow("∫") << u"∫"_s << u"d/dx"_s << u"diff(▢; x)"_s;
    QTest::newRow("Σ") << u"Σ"_s << u"Π"_s << u"product(▢; ▢; ▢)"_s;
    QTest::newRow("→x") << u"→x"_s << u"Ans"_s << u"Ans"_s;
    QTest::newRow("±") << u"±"_s << u"%"_s << u"%"_s;
}

void KeyTableCheck::secondFunctions()
{
    QFETCH(QString, label);
    QFETCH(QString, secondLabel);
    QFETCH(QString, secondInsert);
    const Key key = scientificKeyLabelled(label);
    QVERIFY2(!key.name.isEmpty(), "the key is on the Scientific Keypad");
    QCOMPARE(key.secondLabel, secondLabel);
    const Key second = key.secondFunction();
    QCOMPARE(second.label, secondLabel);
    QCOMPARE(second.insert, secondInsert);
    QCOMPARE(second.command, KeyCommand::Insert);
}

void KeyTableCheck::onlyTheSpecKeysHaveSecondFunctions()
{
    QStringList withSecond;
    for (const KeyBlock &block : {scientificFunctions(), scientificPad()})
        for (const Key &key : block.keys)
            if (key.hasSecondFunction())
                withSecond << key.label;
    withSecond.sort();
    QStringList expected = {u"x²"_s, u"xʸ"_s, u"√x"_s, u"x⁻¹"_s, u"n!"_s, u"sin"_s,
                            u"cos"_s, u"tan"_s, u"ln"_s, u"log"_s, u"π"_s, u"mod"_s,
                            u"∫"_s, u"Σ"_s, kMatrixIcon, u"→x"_s, u"±"_s};
    expected.sort();
    QCOMPARE(withSecond, expected);
}

void KeyTableCheck::everyInsertingKeyInsertsItsOwnText()
{
    const QHash<QString, QString> expected = {
        {u"0"_s, u"0"_s},        {u"1"_s, u"1"_s},          {u"2"_s, u"2"_s},
        {u"3"_s, u"3"_s},        {u"4"_s, u"4"_s},          {u"5"_s, u"5"_s},
        {u"6"_s, u"6"_s},        {u"7"_s, u"7"_s},          {u"8"_s, u"8"_s},
        {u"9"_s, u"9"_s},        {u"."_s, u"."_s},          {u"+"_s, u"+"_s},
        {u"−"_s, u"−"_s},        {u"×"_s, u"×"_s},          {u"÷"_s, u"÷"_s},
        {u"%"_s, u"%"_s},        {u"("_s, u"("_s},          {u")"_s, u")"_s},
        {u"x²"_s, u"^2"_s},      {u"x³"_s, u"^3"_s},        {u"xʸ"_s, u"^"_s},
        {u"√x"_s, u"√("_s},      {u"∛x"_s, u"cbrt("_s},     {u"ʸ√x"_s, u"root(▢; ▢)"_s},
        {u"x⁻¹"_s, u"^(−1)"_s},  {u"|x|"_s, u"abs("_s},     {u"n!"_s, u"!"_s},
        {u"nCr"_s, u"comb(▢; ▢)"_s}, {u"nPr"_s, u"perm(▢; ▢)"_s},
        {u"sin"_s, u"sin("_s},   {u"cos"_s, u"cos("_s},     {u"tan"_s, u"tan("_s},
        {u"sin⁻¹"_s, u"asin("_s}, {u"cos⁻¹"_s, u"acos("_s}, {u"tan⁻¹"_s, u"atan("_s},
        {u"sinh"_s, u"sinh("_s}, {u"cosh"_s, u"cosh("_s},   {u"tanh"_s, u"tanh("_s},
        {u"ln"_s, u"ln("_s},     {u"log"_s, u"log("_s},     {u"eˣ"_s, u"e^("_s},
        {u"10ˣ"_s, u"10^("_s},   {u"π"_s, u"π"_s},          {u"e"_s, u"e"_s},
        {u"EXP"_s, u"E"_s},      {u"mod"_s, u" mod "_s},    {u"gcd"_s, u"gcd(▢; ▢)"_s},
        {u"lcm"_s, u"lcm(▢; ▢)"_s}, {u"∫"_s, u"integrate(▢; ▢; ▢)"_s},
        {u"d/dx"_s, u"diff(▢; x)"_s}, {u"Σ"_s, u"sum(▢; ▢; ▢)"_s},
        {u"Π"_s, u"product(▢; ▢; ▢)"_s}, {u"det"_s, u"det("_s}, {u"A⁻¹"_s, u"inverse("_s},
        {u"Aᵀ"_s, u"transpose("_s}, {u"rank"_s, u"rk("_s}, {u"trace"_s, u"trace("_s},
        {u"Ans"_s, u"Ans"_s},    {u"MR"_s, u"M"_s}};
    QSet<QString> seen;
    for (const KeyBlock &block : everyBlock())
        for (const Key &key : block.keys) {
            if (key.command != KeyCommand::Insert && key.command != KeyCommand::MatrixFunction)
                continue;
            QVERIFY2(expected.contains(key.label), qPrintable(key.label));
            QCOMPARE(key.insert, expected.value(key.label));
            seen.insert(key.label);
        }
    QCOMPARE(seen.size(), expected.size());
}

void KeyTableCheck::inserts_data()
{
    QTest::addColumn<QString>("label");
    QTest::addColumn<QString>("insert");

    QTest::newRow("integral") << u"∫"_s << u"integrate(▢; ▢; ▢)"_s;
    QTest::newRow("derivative") << u"d/dx"_s << u"diff(▢; x)"_s;
    QTest::newRow("sum") << u"Σ"_s << u"sum(▢; ▢; ▢)"_s;
    QTest::newRow("product") << u"Π"_s << u"product(▢; ▢; ▢)"_s;
    QTest::newRow("combinations") << u"nCr"_s << u"comb(▢; ▢)"_s;
    QTest::newRow("permutations") << u"nPr"_s << u"perm(▢; ▢)"_s;
    QTest::newRow("nth root") << u"ʸ√x"_s << u"root(▢; ▢)"_s;
    QTest::newRow("reciprocal") << u"x⁻¹"_s << u"^(−1)"_s;
    QTest::newRow("EXP") << u"EXP"_s << u"E"_s;
    QTest::newRow("mod") << u"mod"_s << u" mod "_s;
    QTest::newRow("MR") << u"MR"_s << u"M"_s;
    QTest::newRow("Ans") << u"Ans"_s << u"Ans"_s;
    QTest::newRow("minus sign") << u"−"_s << u"−"_s;
    QTest::newRow("times") << u"×"_s << u"×"_s;
    QTest::newRow("square root") << u"√x"_s << u"√("_s;
    QTest::newRow("hyperbolic") << u"sinh"_s << u"sinh("_s;
}

void KeyTableCheck::inserts()
{
    QFETCH(QString, label);
    QFETCH(QString, insert);
    const Key key = keyLabelled(label);
    QCOMPARE(key.command, KeyCommand::Insert);
    QCOMPARE(key.insert, insert);
}

void KeyTableCheck::kinds()
{
    for (const QString &digit : {u"0"_s, u"5"_s, u"9"_s, u"."_s})
        QCOMPARE(keyLabelled(digit).kind, u"digit"_s);
    for (const QString &operation : {u"+"_s, u"−"_s, u"×"_s, u"÷"_s, u"%"_s, u"±"_s})
        QCOMPARE(keyLabelled(operation).kind, u"operator"_s);
    for (int digit = 0; digit <= 9; ++digit)
        QCOMPARE(keyLabelled(QString::number(digit)).kind, u"digit"_s);
    QCOMPARE(keyLabelled(u"="_s).kind, u"equals"_s);
    for (const QString &function : {u"sin"_s, u"AC"_s, u"("_s, u"Ans"_s, u"⇧"_s})
        QCOMPARE(keyLabelled(function).kind, u"function"_s);
    QCOMPARE(keyLabelled(u"="_s).command, KeyCommand::Equals);
    QCOMPARE(keyLabelled(u"AC"_s).command, KeyCommand::Clear);
    QCOMPARE(keyLabelled(kBackspaceIcon).command, KeyCommand::Backspace);
    QCOMPARE(keyLabelled(u"±"_s).command, KeyCommand::Negate);
    QVERIFY(keyLabelled(u"⇧"_s).isShift());
    QCOMPARE(keyLabelled(u"M+"_s).command, KeyCommand::MemoryAdd);
    QCOMPARE(keyLabelled(u"M−"_s).command, KeyCommand::MemorySubtract);
}

void KeyTableCheck::storeOpensMore()
{
    QVERIFY(keyLabelled(u"→x"_s).more);
    QCOMPARE(keyLabelled(u"→x"_s).command, KeyCommand::Store);
    QVERIFY(!keyLabelled(u"sin"_s).more);
}

void KeyTableCheck::matrixKeysApplyToAMatrix_data()
{
    QTest::addColumn<QString>("label");
    QTest::addColumn<QString>("opening");

    QTest::newRow("determinant") << u"det"_s << u"det("_s;
    QTest::newRow("inverse") << u"A⁻¹"_s << u"inverse("_s;
    QTest::newRow("transpose") << u"Aᵀ"_s << u"transpose("_s;
    QTest::newRow("matrix rank, not the statistics rank") << u"rank"_s << u"rk("_s;
    QTest::newRow("trace") << u"trace"_s << u"trace("_s;
}

void KeyTableCheck::matrixKeysApplyToAMatrix()
{
    QFETCH(QString, label);
    QFETCH(QString, opening);
    const Key key = keyLabelled(label);
    QCOMPARE(key.command, KeyCommand::MatrixFunction);
    QCOMPARE(key.insert, opening);
}

void KeyTableCheck::matrixKeysSecondFunctionAppliesToo()
{
    const Key matrix = scientificKeyLabelled(kMatrixIcon);
    QCOMPARE(matrix.command, KeyCommand::Matrix);
    const Key second = matrix.secondFunction();
    QCOMPARE(second.label, u"det"_s);
    QCOMPARE(second.command, KeyCommand::MatrixFunction);
    QCOMPARE(second.insert, u"det("_s);
}

std::unique_ptr<QObject> keyTableCheck()
{
    return std::make_unique<KeyTableCheck>();
}

#include "keytablecheck.moc"
