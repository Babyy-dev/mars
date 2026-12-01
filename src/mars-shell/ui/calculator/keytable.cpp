#include "keytable.h"

#include <QHash>
#include <QStringList>

using namespace Qt::StringLiterals;

namespace {

const QString kDigit = u"digit"_s;
const QString kOperator = u"operator"_s;
const QString kEquals = u"equals"_s;
const QString kFunction = u"function"_s;
const QString kBackspaceGlyph = u"\U000F0B5C"_s;
const QString kMatrixGlyph = u"\U000F0628"_s;

Key literal(const QString &name, const QString &label, const QString &kind)
{
    return {.name = name, .label = label, .kind = kind, .insert = label};
}

Key inserting(const QString &name, const QString &label, const QString &insert)
{
    return {.name = name, .label = label, .kind = kFunction, .insert = insert};
}

Key withSecond(Key key, const QString &label, const QString &insert)
{
    key.secondLabel = label;
    key.secondInsert = insert;
    return key;
}

Key acting(const QString &name, const QString &label, const QString &kind, KeyCommand command)
{
    return {.name = name, .label = label, .kind = kind, .command = command};
}

Key applying(const QString &name, const QString &label, const QString &opening)
{
    return {.name = name,
            .label = label,
            .kind = kFunction,
            .command = KeyCommand::MatrixFunction,
            .insert = opening};
}

Key matrixKey()
{
    Key key = withSecond(acting(u"mat"_s, kMatrixGlyph, kFunction, KeyCommand::Matrix), u"det"_s,
                         u"det("_s);
    key.secondCommand = KeyCommand::MatrixFunction;
    return key;
}

QList<Key> everyKey()
{
    QList<Key> keys;
    for (int digit = 0; digit <= 9; ++digit)
        keys << literal(u"d"_s + QString::number(digit), QString::number(digit), kDigit);
    keys << literal(u"dot"_s, u"."_s, kDigit) << literal(u"add"_s, u"+"_s, kOperator)
         << literal(u"sub"_s, u"−"_s, kOperator) << literal(u"mul"_s, u"×"_s, kOperator)
         << literal(u"div"_s, u"÷"_s, kOperator) << literal(u"pct"_s, u"%"_s, kOperator)
         << withSecond(acting(u"neg"_s, u"±"_s, kOperator, KeyCommand::Negate), u"%"_s, u"%"_s)
         << acting(u"eq"_s, u"="_s, kEquals, KeyCommand::Equals)
         << acting(u"ac"_s, u"AC"_s, kFunction, KeyCommand::Clear)
         << acting(u"back"_s, kBackspaceGlyph, kFunction, KeyCommand::Backspace)
         << literal(u"lp"_s, u"("_s, kFunction) << literal(u"rp"_s, u")"_s, kFunction)
         << withSecond(inserting(u"sq"_s, u"x²"_s, u"^2"_s), u"x³"_s, u"^3"_s)
         << inserting(u"cube"_s, u"x³"_s, u"^3"_s)
         << withSecond(inserting(u"pow"_s, u"xʸ"_s, u"^"_s), u"ʸ√x"_s, u"root(▢; ▢)"_s)
         << inserting(u"root"_s, u"ʸ√x"_s, u"root(▢; ▢)"_s)
         << withSecond(inserting(u"sqrt"_s, u"√x"_s, u"√("_s), u"∛x"_s, u"cbrt("_s)
         << inserting(u"cbrt"_s, u"∛x"_s, u"cbrt("_s)
         << withSecond(inserting(u"inv"_s, u"x⁻¹"_s, u"^(−1)"_s), u"|x|"_s, u"abs("_s)
         << inserting(u"abs"_s, u"|x|"_s, u"abs("_s)
         << withSecond(inserting(u"fact"_s, u"n!"_s, u"!"_s), u"nCr"_s, u"comb(▢; ▢)"_s)
         << inserting(u"comb"_s, u"nCr"_s, u"comb(▢; ▢)"_s)
         << inserting(u"perm"_s, u"nPr"_s, u"perm(▢; ▢)"_s);
    for (const QString &trig : {u"sin"_s, u"cos"_s, u"tan"_s})
        keys << withSecond(inserting(trig, trig, trig + u"("_s), trig + u"⁻¹"_s,
                           u"a"_s + trig + u"("_s);
    for (const QString &trig : {u"sin"_s, u"cos"_s, u"tan"_s})
        keys << inserting(u"a"_s + trig, trig + u"⁻¹"_s, u"a"_s + trig + u"("_s);
    for (const QString &hyperbolic : {u"sinh"_s, u"cosh"_s, u"tanh"_s})
        keys << inserting(hyperbolic, hyperbolic, hyperbolic + u"("_s);
    keys << withSecond(inserting(u"ln"_s, u"ln"_s, u"ln("_s), u"eˣ"_s, u"e^("_s)
         << withSecond(inserting(u"log"_s, u"log"_s, u"log("_s), u"10ˣ"_s, u"10^("_s)
         << inserting(u"ex"_s, u"eˣ"_s, u"e^("_s) << inserting(u"tenx"_s, u"10ˣ"_s, u"10^("_s)
         << withSecond(inserting(u"pi"_s, u"π"_s, u"π"_s), u"e"_s, u"e"_s)
         << inserting(u"e"_s, u"e"_s, u"e"_s) << inserting(u"exp"_s, u"EXP"_s, u"E"_s)
         << withSecond(inserting(u"mod"_s, u"mod"_s, u" mod "_s), u"gcd"_s, u"gcd(▢; ▢)"_s)
         << inserting(u"gcd"_s, u"gcd"_s, u"gcd(▢; ▢)"_s)
         << inserting(u"lcm"_s, u"lcm"_s, u"lcm(▢; ▢)"_s)
         << withSecond(inserting(u"int"_s, u"∫"_s, u"integrate(▢; ▢; ▢)"_s), u"d/dx"_s,
                       u"diff(▢; x)"_s)
         << inserting(u"ddx"_s, u"d/dx"_s, u"diff(▢; x)"_s)
         << withSecond(inserting(u"sum"_s, u"Σ"_s, u"sum(▢; ▢; ▢)"_s), u"Π"_s,
                       u"product(▢; ▢; ▢)"_s)
         << inserting(u"prod"_s, u"Π"_s, u"product(▢; ▢; ▢)"_s)
         << matrixKey()
         << applying(u"det"_s, u"det"_s, u"det("_s)
         << applying(u"inverse"_s, u"A⁻¹"_s, u"inverse("_s)
         << applying(u"transpose"_s, u"Aᵀ"_s, u"transpose("_s)
         << applying(u"rank"_s, u"rank"_s, u"rk("_s)
         << applying(u"trace"_s, u"trace"_s, u"trace("_s);
    Key store = withSecond(acting(u"store"_s, u"→x"_s, kFunction, KeyCommand::Store), u"Ans"_s,
                           u"Ans"_s);
    store.more = true;
    keys << store << acting(u"shift"_s, u"⇧"_s, kFunction, KeyCommand::Shift)
         << inserting(u"ans"_s, u"Ans"_s, u"Ans"_s)
         << acting(u"mplus"_s, u"M+"_s, kFunction, KeyCommand::MemoryAdd)
         << acting(u"mminus"_s, u"M−"_s, kFunction, KeyCommand::MemorySubtract)
         << inserting(u"mr"_s, u"MR"_s, u"M"_s);
    return keys;
}

const QHash<QString, Key> &keysByName()
{
    static const QHash<QString, Key> keys = [] {
        QHash<QString, Key> byName;
        for (const Key &key : everyKey())
            byName.insert(key.name, key);
        return byName;
    }();
    return keys;
}

KeyBlock block(const QString &name, int columns, const QStringList &keyNames)
{
    KeyBlock built{.name = name, .columns = columns};
    for (const QString &keyName : keyNames)
        built.keys << keysByName().value(keyName);
    return built;
}

}

const KeyBlock &simpleFunctions()
{
    static const KeyBlock keys = block({}, 4,
                                       {u"lp"_s, u"rp"_s, u"sqrt"_s, u"sq"_s, u"mplus"_s,
                                        u"mminus"_s, u"mr"_s, u"inv"_s});
    return keys;
}

const KeyBlock &simplePad()
{
    static const KeyBlock keys = block(
        {}, 4,
        {u"ac"_s, u"back"_s, u"pct"_s, u"div"_s, u"d7"_s, u"d8"_s, u"d9"_s, u"mul"_s, u"d4"_s,
         u"d5"_s, u"d6"_s, u"sub"_s, u"d1"_s, u"d2"_s, u"d3"_s, u"add"_s, u"neg"_s, u"d0"_s,
         u"dot"_s, u"eq"_s});
    return keys;
}

const KeyBlock &scientificFunctions()
{
    static const KeyBlock keys = block(
        {}, 5,
        {u"shift"_s, u"int"_s, u"sum"_s, u"mat"_s, u"store"_s, u"sin"_s, u"cos"_s, u"tan"_s,
         u"ln"_s, u"log"_s, u"sq"_s, u"pow"_s, u"sqrt"_s, u"inv"_s, u"fact"_s, u"pi"_s, u"lp"_s,
         u"rp"_s, u"exp"_s, u"mod"_s});
    return keys;
}

const KeyBlock &scientificPad()
{
    static const KeyBlock keys = block(
        {}, 5,
        {u"d7"_s, u"d8"_s, u"d9"_s, u"back"_s, u"ac"_s, u"d4"_s, u"d5"_s, u"d6"_s, u"mul"_s,
         u"div"_s, u"d1"_s, u"d2"_s, u"d3"_s, u"add"_s, u"sub"_s, u"d0"_s, u"dot"_s, u"neg"_s,
         u"ans"_s, u"eq"_s});
    return keys;
}

const QList<KeyBlock> &boardGroups()
{
    static const QList<KeyBlock> groups = {
        block(u"Trigonometry"_s, 3,
              {u"sin"_s, u"cos"_s, u"tan"_s, u"asin"_s, u"acos"_s, u"atan"_s, u"sinh"_s,
               u"cosh"_s, u"tanh"_s}),
        block(u"Powers and logs"_s, 5,
              {u"sq"_s, u"cube"_s, u"pow"_s, u"sqrt"_s, u"cbrt"_s, u"root"_s, u"ln"_s, u"log"_s,
               u"ex"_s, u"tenx"_s}),
        block(u"Calculus"_s, 4, {u"int"_s, u"ddx"_s, u"sum"_s, u"prod"_s}),
        block(u"Numbers"_s, 4,
              {u"inv"_s, u"abs"_s, u"fact"_s, u"comb"_s, u"perm"_s, u"mod"_s, u"gcd"_s, u"lcm"_s,
               u"pi"_s, u"e"_s, u"exp"_s, u"pct"_s}),
        block(u"Matrices"_s, 3,
              {u"mat"_s, u"det"_s, u"inverse"_s, u"transpose"_s, u"rank"_s, u"trace"_s}),
        block(u"Variables"_s, 3,
              {u"store"_s, u"mplus"_s, u"mminus"_s, u"mr"_s, u"lp"_s, u"rp"_s}),
    };
    return groups;
}
