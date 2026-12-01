#include <QTest>

#include "enginecheck.h"

using namespace Qt::StringLiterals;

class FeatureCheck : public EngineCheck
{
    Q_OBJECT
public:
    using EngineCheck::EngineCheck;

private Q_SLOTS:
    void featureTable_data();
    void featureTable();
    void limitInRadians();
    void currencyConverts();
    void currencyIsLinearInTheAmount();
    void currencyRoundTrips();
};

void FeatureCheck::featureTable_data()
{
    QTest::addColumn<QString>("typed");
    QTest::addColumn<QString>("result");

    QTest::newRow("percent of a sum") << u"80 + 15%"_s << u"92"_s;
    QTest::newRow("percent of a product") << u"15% * 80"_s << u"12"_s;
    QTest::newRow("EXP") << u"2E3"_s << u"2000"_s;
    QTest::newRow("nth root") << u"root(32; 5)"_s << u"2"_s;
    QTest::newRow("log in a base") << u"log(8; 2)"_s << u"3"_s;
    QTest::newRow("inverse sine") << u"asin(0.5)"_s << u"30"_s;
    QTest::newRow("hyperbolic") << u"sinh(0)"_s << u"0"_s;
    QTest::newRow("angle conversion") << u"2 rad to deg"_s << u"114.591\u202f559\u202f026°"_s;
    QTest::newRow("sexagesimal") << u"30.2625° to sexagesimal"_s << u"30°15′45″"_s;
    QTest::newRow("fraction") << u"1.75 to fraction"_s << u"1 + 3/4"_s;
    QTest::newRow("factorial") << u"5!"_s << u"120"_s;
    QTest::newRow("combinations") << u"comb(5;2)"_s << u"10"_s;
    QTest::newRow("permutations") << u"perm(5;2)"_s << u"20"_s;
    QTest::newRow("gcd") << u"gcd(12;18)"_s << u"6"_s;
    QTest::newRow("lcm") << u"lcm(4;6)"_s << u"12"_s;
    QTest::newRow("mod") << u"mod(17;5)"_s << u"2"_s;
    QTest::newRow("abs") << u"abs(-3)"_s << u"3"_s;
    QTest::newRow("to hex") << u"255 to hex"_s << u"0xFF"_s;
    QTest::newRow("binary input") << u"0b101"_s << u"5"_s;
    QTest::newRow("to scientific") << u"12345 to scientific"_s << u"1.2345 × 10⁴"_s;
    QTest::newRow("to engineering") << u"12345 to engineering"_s << u"12.345 × 10³"_s;
    QTest::newRow("to factors") << u"12 to factors"_s << u"2² × 3"_s;
    QTest::newRow("complex product") << u"(1+2i)*(3-i)"_s << u"5 + 5i"_s;
    QTest::newRow("conjugate") << u"conj(1+2i)"_s << u"1 − 2i"_s;
    QTest::newRow("argument") << u"arg(i)"_s << u"90"_s;
    QTest::newRow("complex range") << u"sqrt(-4)"_s << u"2i"_s;
    QTest::newRow("series sum") << u"sum(x^2; 1; 10)"_s << u"385"_s;
    QTest::newRow("series product") << u"product(x; 1; 5)"_s << u"120"_s;
    QTest::newRow("definite integral") << u"integrate(x^2; 0; 3)"_s << u"9"_s;
    QTest::newRow("derivative") << u"diff(x^3; x)"_s << u"3x²"_s;
    QTest::newRow("equation") << u"x^2 - 5x + 6 = 0"_s << u"x = 3 or x = 2"_s;
    QTest::newRow("mean") << u"mean(1;2;3;4)"_s << u"2.5"_s;
    QTest::newRow("median") << u"median(1;3;2)"_s << u"2"_s;
    QTest::newRow("percentile") << u"percentile([1 2 3 4 5]; 50)"_s << u"3"_s;
    QTest::newRow("unit conversion") << u"5 ft to cm"_s << u"152.4\u202fcm"_s;
    QTest::newRow("constant") << u"planck"_s << u"6.626\u202f070\u202f15 × 10^−34\u202fJ·s"_s;
}

void FeatureCheck::featureTable()
{
    QFETCH(QString, typed);
    QFETCH(QString, result);
    const Answer answer = committed(typed);
    QCOMPARE(answer.error, QString());
    QCOMPARE(answer.result, result);
}

void FeatureCheck::limitInRadians()
{
    m_engine.setAngle(Engine::Angle::Radians);
    QCOMPARE(committed(u"limit(sin(x)/x; 0)"_s).result, u"1"_s);
    m_engine.setAngle(Engine::Angle::Degrees);
}

namespace {

double amountOf(const QString &result, const QString &symbol)
{
    QString digits = result;
    if (!digits.startsWith(symbol))
        return -1;
    digits.remove(0, symbol.size());
    digits.remove(u'\u202f');
    bool parsed = false;
    const double amount = digits.toDouble(&parsed);
    return parsed ? amount : -1;
}

}

void FeatureCheck::currencyConverts()
{
    const Answer answer = committed(u"100 USD to INR"_s);
    QCOMPARE(answer.error, QString());
    const double rupees = amountOf(answer.result, u"₹"_s);
    QVERIFY2(rupees > 1000 && rupees < 50000, qPrintable(answer.result));
    QCOMPARE(committed(u"0 USD to INR"_s).result, u"₹0"_s);
}

void FeatureCheck::currencyIsLinearInTheAmount()
{
    const double one = amountOf(committed(u"1 USD to INR"_s).result, u"₹"_s);
    const double fifty = amountOf(committed(u"50 USD to INR"_s).result, u"₹"_s);
    const double hundred = amountOf(committed(u"100 USD to INR"_s).result, u"₹"_s);
    QVERIFY(one > 0);
    QVERIFY(qAbs(hundred - 2 * fifty) < hundred * 1e-4);
    QVERIFY(qAbs(hundred - 100 * one) < hundred * 1e-3);
}

void FeatureCheck::currencyRoundTrips()
{
    const double euros = amountOf(committed(u"100 USD to EUR"_s).result, u"€"_s);
    QVERIFY(euros > 10 && euros < 1000);
    const QString back = committed(QString::number(euros, 'f', 4) + u" EUR to USD"_s).result;
    QVERIFY(qAbs(amountOf(back, u"$"_s) - 100) < 0.05);
}

std::unique_ptr<QObject> featureCheck(Engine &engine)
{
    return std::make_unique<FeatureCheck>(engine);
}

#include "featurecheck.moc"
