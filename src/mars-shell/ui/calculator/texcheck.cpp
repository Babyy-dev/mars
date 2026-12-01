#include <QTest>
#include <libqalculate/qalculate.h>
#include <memory>

#include "tex.h"

using namespace Qt::StringLiterals;

class TexCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void cleanupTestCase();
    void drawsWhatTheEngineRead_data();
    void drawsWhatTheEngineRead();
    void showsOnlyWhatDiffersFromTheLine_data();
    void showsOnlyWhatDiffersFromTheLine();
    void blanksStayApartFromTheirNeighbours();

private:
    Echo echoOfTyped(const QString &text) const;

    std::unique_ptr<Calculator> m_calculator;
};

void TexCheck::initTestCase()
{
    m_calculator = std::make_unique<Calculator>();
    m_calculator->useDecimalPoint();
    QVERIFY(m_calculator->loadGlobalDefinitions());
}

void TexCheck::cleanupTestCase()
{
    m_calculator.reset();
}

Echo TexCheck::echoOfTyped(const QString &text) const
{
    ParseOptions options;
    options.limit_implicit_multiplication = true;
    options.angle_unit = ANGLE_UNIT_DEGREES;
    EvaluationOptions evaluation;
    evaluation.parse_options = options;
    std::string expression =
        m_calculator->unlocalizeExpression(withBlanksQuoted(text).toStdString(), options);
    std::string conversion;
    m_calculator->separateToExpression(expression, conversion, evaluation);
    return echoOf(m_calculator->parse(expression, options), conversion);
}

void TexCheck::drawsWhatTheEngineRead_data()
{
    QTest::addColumn<QString>("typed");
    QTest::addColumn<QString>("tex");

    QTest::newRow("fraction") << u"1/3+2"_s << u"\\frac{1}{3}+2"_s;
    QTest::newRow("fraction of products") << u"x/(y*z)"_s << u"\\frac{x}{y\\,z}"_s;
    QTest::newRow("fraction over a fraction") << u"(1/2)/3"_s << u"\\frac{\\frac{1}{2}}{3}"_s;
    QTest::newRow("sum over a number") << u"(x+1)/2"_s << u"\\frac{x+1}{2}"_s;
    QTest::newRow("negative fraction") << u"-1/2"_s << u"-\\frac{1}{2}"_s;
    QTest::newRow("nested roots") << u"sqrt(1+sqrt(x))"_s << u"\\sqrt{1+\\sqrt{x}}"_s;
    QTest::newRow("cube root") << u"cbrt(8)"_s << u"\\sqrt[3]{8}"_s;
    QTest::newRow("nth root") << u"root(8;3)"_s << u"\\sqrt[3]{8}"_s;
    QTest::newRow("power of a root") << u"sqrt(x)^2"_s << u"\\left(\\sqrt{x}\\right)^{2}"_s;
    QTest::newRow("sum with limits") << u"sum(x^2;1;10)"_s << u"\\sum_{x=1}^{10} x^{2}"_s;
    QTest::newRow("sum index from its term") << u"sum(y^2;1;3)"_s << u"\\sum_{y=1}^{3} y^{2}"_s;
    QTest::newRow("product with limits") << u"product(x;1;5)"_s << u"\\prod_{x=1}^{5} x"_s;
    QTest::newRow("integral with limits")
        << u"integrate(x^2;0;1)"_s << u"\\int_{0}^{1} x^{2}\\,\\mathrm{d}x"_s;
    QTest::newRow("integral limits in order")
        << u"integrate(x;2;5)"_s << u"\\int_{2}^{5} x\\,\\mathrm{d}x"_s;
    QTest::newRow("sum limits in order") << u"sum(k;3;7)"_s << u"\\sum_{k=3}^{7} k"_s;
    QTest::newRow("limit at a point") << u"limit(sin(x)/x;0)"_s
                                      << u"\\lim_{x\\to 0} \\frac{\\sin\\left(x\\mathrm{°}\\right)}{x}"_s;
    QTest::newRow("integral in a variable")
        << u"integrate(x^2;x)"_s << u"\\int x^{2}\\,\\mathrm{d}x"_s;
    QTest::newRow("derivative") << u"diff(x^2;x)"_s << u"\\frac{\\mathrm{d}}{\\mathrm{d}x}x^{2}"_s;
    QTest::newRow("second derivative")
        << u"diff(x^3;x;2)"_s << u"\\frac{\\mathrm{d}^{2}}{\\mathrm{d}x^{2}}x^{3}"_s;
    QTest::newRow("derivative at a point")
        << u"diff(x^3;x;1;2)"_s
        << u"\\left.\\frac{\\mathrm{d}}{\\mathrm{d}x}x^{3}\\right|_{x=2}"_s;
    QTest::newRow("limit from below")
        << u"limit(1/x;0;x;-1)"_s << u"\\lim_{x\\to {0}^{-}} \\frac{1}{x}"_s;
    QTest::newRow("matrix") << u"[1 2;3 4]"_s << u"\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix}"_s;
    QTest::newRow("vector") << u"[1 2 3]"_s << u"\\begin{bmatrix}1&2&3\\end{bmatrix}"_s;
    QTest::newRow("unit") << u"5 ft"_s << u"5\\,\\mathrm{ft}"_s;
    QTest::newRow("unit quotient") << u"10 m/s"_s << u"10\\,\\mathrm{m}/\\mathrm{s}"_s;
    QTest::newRow("angle unit") << u"30°"_s << u"30\\mathrm{°}"_s;
    QTest::newRow("conversion")
        << u"5 ft to cm"_s << u"5\\,\\mathrm{ft}\\;\\to\\;\\mathrm{cm}"_s;
    QTest::newRow("constants upright") << u"2pi+e"_s << u"2\\mathrm{π}+\\mathrm{e}"_s;
    QTest::newRow("grouped digits") << u"1234567.891"_s << u"1\\,234\\,567.891"_s;
    QTest::newRow("exponent") << u"1.5e-20"_s << u"1.5\\times 10^{-20}"_s;
    QTest::newRow("brackets a subtracted sum") << u"x-(y-z)"_s << u"x-\\left(y-z\\right)"_s;
    QTest::newRow("no brackets for a product") << u"x-(y*z)"_s << u"x-y\\,z"_s;
    QTest::newRow("brackets a negative factor") << u"2*-3"_s << u"2\\times \\left(-3\\right)"_s;
    QTest::newRow("brackets a negative base") << u"(-2)^2"_s << u"\\left(-2\\right)^{2}"_s;
    QTest::newRow("minus binds after the power") << u"-x^2"_s << u"-x^{2}"_s;
    QTest::newRow("brackets a power base") << u"(2^3)^2"_s << u"\\left(2^{3}\\right)^{2}"_s;
    QTest::newRow("exponent tower") << u"2^3^2"_s << u"2^{3^{2}}"_s;
    QTest::newRow("implicit multiplication") << u"2(x+1)"_s << u"2\\left(x+1\\right)"_s;
    QTest::newRow("times before a fraction") << u"2*(1/3)"_s << u"2\\times \\frac{1}{3}"_s;
    QTest::newRow("function") << u"sin(30)"_s << u"\\sin\\left(30\\mathrm{°}\\right)"_s;
    QTest::newRow("logarithm base") << u"log(8;2)"_s << u"\\log_{2}\\left(8\\right)"_s;
    QTest::newRow("absolute value") << u"abs(x-1)"_s << u"\\left|x-1\\right|"_s;
    QTest::newRow("factorial of a sum") << u"(x+1)!"_s << u"\\left(x+1\\right)!"_s;
    QTest::newRow("binomial") << u"comb(5;2)"_s << u"\\binom{5}{2}"_s;
    QTest::newRow("list argument") << u"max(1;2;3)"_s << u"\\max\\left(1, 2, 3\\right)"_s;
    QTest::newRow("default arguments left out") << u"round(2.5)"_s
                                                << u"\\mathrm{round}\\left(2.5\\right)"_s;
    QTest::newRow("integral template")
        << u"integrate(▢; ▢; ▢)"_s
        << u"\\int_{\\square }^{\\square } \\square \\,\\mathrm{d}x"_s;
    QTest::newRow("sum template")
        << u"sum(▢; ▢; ▢)"_s << u"\\sum_{x=\\square }^{\\square } \\square "_s;
    QTest::newRow("template short of arguments")
        << u"sum(▢)"_s << u"\\mathrm{sum}\\left(\\square \\right)"_s;
}

void TexCheck::drawsWhatTheEngineRead()
{
    QFETCH(QString, typed);
    QFETCH(QString, tex);
    QCOMPARE(echoOfTyped(typed).tex, tex);
}

void TexCheck::showsOnlyWhatDiffersFromTheLine_data()
{
    QTest::addColumn<QString>("typed");
    QTest::addColumn<bool>("worthShowing");

    QTest::newRow("plain arithmetic") << u"12*7+3"_s << false;
    QTest::newRow("stacked fraction") << u"1/3+2"_s << true;
    QTest::newRow("units") << u"10 m/s"_s << false;
    QTest::newRow("conversion") << u"5 ft to cm"_s << false;
    QTest::newRow("function") << u"sin(30)"_s << false;
    QTest::newRow("power") << u"2^10"_s << true;
    QTest::newRow("root") << u"sqrt(2)"_s << true;
    QTest::newRow("matrix") << u"[1 2;3 4]"_s << true;
    QTest::newRow("blank") << u"▢+1"_s << true;
}

void TexCheck::showsOnlyWhatDiffersFromTheLine()
{
    QFETCH(QString, typed);
    QFETCH(bool, worthShowing);
    QCOMPARE(echoOfTyped(typed).worthShowing, worthShowing);
}

void TexCheck::blanksStayApartFromTheirNeighbours()
{
    QCOMPARE(withBlanksQuoted(u"▢x"_s), u"\"▢\"x"_s);
    QCOMPARE(echoOfTyped(u"▢x"_s).tex, u"\\square \\,x"_s);
}

QTEST_GUILESS_MAIN(TexCheck)

#include "texcheck.moc"
