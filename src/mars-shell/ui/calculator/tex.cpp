#include "tex.h"

#include <QSet>
#include <QStringList>
#include <algorithm>
#include <libqalculate/qalculate.h>
#include <optional>
#include <vector>

using namespace Qt::StringLiterals;

namespace {

const QString kTimes = u"\\times "_s;
const QString kThinSpace = u"\\,"_s;
const QString kQuotedBlank = u"\""_s + kBlank + u"\""_s;
constexpr QChar kGroupSeparator = u'\u202F';
constexpr QChar kMinusSign = u'\u2212';
constexpr QChar kExponentMark = u'e';

enum class Binding { Sum, Negated, Product, Stacked, Prefix, Power, Atom };

struct Term
{
    QString tex;
    Binding binding = Binding::Atom;
};

const QSet<QString> &operatorNames()
{
    static const QSet<QString> names{
        u"arccos"_s, u"arcsin"_s, u"arctan"_s, u"arg"_s, u"cos"_s,  u"cosh"_s, u"cot"_s,
        u"coth"_s,   u"det"_s,    u"dim"_s,    u"exp"_s, u"gcd"_s,  u"ln"_s,   u"max"_s,
        u"min"_s,    u"mod"_s,    u"sec"_s,    u"sgn"_s, u"sin"_s,  u"sinh"_s, u"tan"_s,
        u"tanh"_s};
    return names;
}

QString fromStd(const std::string &text)
{
    return QString::fromStdString(text);
}

QString escaped(const QString &text)
{
    static const QString special = u"{}_&$%#"_s;
    QString escapedText;
    for (const QChar character : text) {
        if (special.contains(character))
            escapedText += u'\\';
        escapedText += character;
    }
    return escapedText;
}

QString upright(const QString &text)
{
    return u"\\mathrm{"_s + escaped(text) + u'}';
}

QString braced(const QString &tex)
{
    return u'{' + tex + u'}';
}

QString bracketed(const QString &tex)
{
    return u"\\left("_s + tex + u"\\right)"_s;
}

QString nameTex(const QString &name, bool upright)
{
    if (!upright && name.size() == 1 && name.front().isLetter())
        return name;
    return ::upright(name);
}

QString groupedDigits(QString digits)
{
    return digits.replace(kGroupSeparator, kThinSpace).replace(kMinusSign, u'-');
}

PrintOptions numberOptions()
{
    PrintOptions options;
    options.use_unicode_signs = UNICODE_SIGNS_ON;
    options.digit_grouping = DIGIT_GROUPING_STANDARD;
    options.exp_display = EXP_LOWERCASE_E;
    options.min_exp = EXP_PRECISION;
    options.preserve_precision = true;
    return options;
}

bool isBlank(const MathStructure &node)
{
    return node.isSymbolic() && fromStd(node.symbol()) == kBlank;
}

bool isReciprocal(const MathStructure &node)
{
    return node.isPower() && node[1].isNumber() && node[1].number().isNegative();
}

MathStructure reciprocalOf(const MathStructure &power)
{
    if (power[1].number().isMinusOne())
        return power[0];
    MathStructure positivePower(power);
    positivePower[1].number().negate();
    return positivePower;
}

bool isUnitFactor(const MathStructure &node)
{
    return node.isUnit() || (node.isPower() && node[0].isUnit());
}

bool isUnitQuotient(const MathStructure &product)
{
    for (size_t index = 0; index < product.size(); ++index) {
        if (!isUnitFactor(product[index]))
            return false;
    }
    return true;
}

bool hasReciprocal(const MathStructure &product)
{
    for (size_t index = 0; index < product.size(); ++index) {
        if (isReciprocal(product[index]))
            return true;
    }
    return false;
}

bool isFraction(const MathStructure &node)
{
    return node.isMultiplication() && hasReciprocal(node) && !isUnitQuotient(node);
}

bool startsWithNumeral(const MathStructure &node)
{
    if (node.isNumber() || isFraction(node))
        return true;
    if (node.isPower() || (node.isMultiplication() && node.size() > 0))
        return startsWithNumeral(node[0]);
    return false;
}

const Unit *leadingUnit(const MathStructure &node)
{
    if (node.isUnit())
        return node.unit();
    if (node.isPower() || (node.isMultiplication() && node.size() > 0))
        return leadingUnit(node[0]);
    return nullptr;
}

bool isSymbolUnit(const Unit &unit)
{
    const QString name = fromStd(unit.preferredDisplayName(true, true).name);
    return std::ranges::none_of(name, [](QChar character) { return character.isLetter(); });
}

QString separatorBetween(const MathStructure &previous, const MathStructure &next)
{
    if (startsWithNumeral(next))
        return kTimes;
    if (const Unit *unit = leadingUnit(next))
        return isSymbolUnit(*unit) ? QString() : kThinSpace;
    return previous.isNumber() ? QString() : kThinSpace;
}

bool needsBracketsAsFactor(const Term &factor, bool last)
{
    return factor.binding == Binding::Sum || factor.binding == Binding::Negated ||
           (factor.binding == Binding::Prefix && !last);
}

std::optional<MathStructure> magnitudeOf(const MathStructure &node)
{
    if (node.isNumber() && node.number().isNegative()) {
        Number magnitude(node.number());
        magnitude.negate();
        return MathStructure(magnitude);
    }
    if (node.isNegate())
        return node[0];
    if (!node.isMultiplication() || node.size() < 2)
        return std::nullopt;
    MathStructure product(node);
    if (node[0].isMinusOne()) {
        product.delChild(1);
        if (product.size() == 1 && !isReciprocal(product[0]))
            return product[0];
        return product;
    }
    const std::optional<MathStructure> leading = magnitudeOf(node[0]);
    if (!leading)
        return std::nullopt;
    product[0] = *leading;
    return product;
}

bool namesVariable(const MathStructure &node)
{
    return node.isSymbolic() || (node.isVariable() && !node.variable()->isKnown());
}

MathStructure defaultArgument(const MathStructure &call, size_t index)
{
    return CALCULATOR->parse(call.function()->getDefaultValue(index + 1));
}

bool isDefaultArgument(const MathStructure &call, size_t index)
{
    if (index >= call.size())
        return true;
    if (call.function()->getDefaultValue(index + 1).empty())
        return false;
    return call[index].equals(defaultArgument(call, index));
}

MathStructure impliedVariable(const MathStructure &term)
{
    const MathStructure &found = term.find_x_var();
    if (found.isUndefined() || isBlank(found))
        return MathStructure(CALCULATOR->getVariableById(VARIABLE_ID_X));
    return found;
}

MathStructure variableArgument(const MathStructure &call, size_t index)
{
    if (!isDefaultArgument(call, index))
        return call[index];
    const MathStructure stated = defaultArgument(call, index);
    return stated.isUndefined() ? impliedVariable(call[0]) : stated;
}

size_t shownArgumentCount(const MathStructure &call)
{
    size_t count = call.size();
    const auto required = size_t(std::max(call.function()->minargs(), 0));
    while (count > required && isDefaultArgument(call, count - 1))
        --count;
    return count;
}

bool isListArgument(const MathStructure &call, size_t index)
{
    const Argument *definition = call.function()->getArgumentDefinition(index + 1);
    return definition && definition->type() == ARGUMENT_TYPE_VECTOR && call[index].isVector() &&
           !call[index].isMatrix();
}

QString comparisonSign(ComparisonType type)
{
    switch (type) {
    case COMPARISON_LESS:
        return u"<"_s;
    case COMPARISON_GREATER:
        return u">"_s;
    case COMPARISON_EQUALS_LESS:
        return u"\\leq "_s;
    case COMPARISON_EQUALS_GREATER:
        return u"\\geq "_s;
    case COMPARISON_EQUALS:
        return u"="_s;
    case COMPARISON_NOT_EQUALS:
        return u"\\neq "_s;
    }
    Q_UNREACHABLE();
}

class TexWriter
{
public:
    Term termOf(const MathStructure &node);
    bool laidOut() const { return m_laidOut; }

private:
    Term numeralOf(const Number &magnitude);
    Term negationOf(const MathStructure &magnitude);
    Term sumOf(const MathStructure &sum);
    Term productOf(const MathStructure &product);
    Term factorsOf(const std::vector<MathStructure> &factors);
    Term powerOf(const MathStructure &power);
    Term callOf(const MathStructure &call);
    Term namedCallOf(const MathStructure &call);
    Term rootOf(const MathStructure &radicand, const QString &degree);
    Term factorialOf(const MathStructure &operand);
    Term binomialOf(const MathStructure &call);
    Term bigOperatorOf(const MathStructure &call, const QString &sign);
    Term integralOf(const MathStructure &call);
    Term derivativeOf(const MathStructure &call);
    Term limitOf(const MathStructure &call);
    Term logarithmOf(const MathStructure &call);
    Term matrixOf(const MathStructure &vector);
    Term comparisonOf(const MathStructure &comparison);
    Term symbolOf(const MathStructure &symbol);
    QString operandTex(const MathStructure &operand);
    QString differentialOf(const MathStructure &variable);
    QString rowTex(const MathStructure &row);
    QStringList argumentTexts(const MathStructure &call, size_t index);

    bool m_laidOut = false;
};

Term TexWriter::termOf(const MathStructure &node)
{
    if (const std::optional<MathStructure> magnitude = magnitudeOf(node))
        return negationOf(*magnitude);
    switch (node.type()) {
    case STRUCT_NUMBER:
        return numeralOf(node.number());
    case STRUCT_ADDITION:
        return sumOf(node);
    case STRUCT_MULTIPLICATION:
        return productOf(node);
    case STRUCT_POWER:
        return powerOf(node);
    case STRUCT_FUNCTION:
        return callOf(node);
    case STRUCT_VECTOR:
        return matrixOf(node);
    case STRUCT_COMPARISON:
        return comparisonOf(node);
    case STRUCT_SYMBOLIC:
        return symbolOf(node);
    case STRUCT_UNIT: {
        const QString prefix =
            node.prefix() ? fromStd(node.prefix()->preferredDisplayName(true, true).name) : QString();
        const QString unit =
            fromStd(node.unit()->preferredDisplayName(true, true, node.isPlural()).name);
        return {upright(prefix + unit)};
    }
    case STRUCT_VARIABLE: {
        const Variable &variable = *node.variable();
        const QString name = fromStd(variable.preferredDisplayName(true, true).name);
        return {nameTex(name, variable.isKnown() && !variable.isLocal())};
    }
    default:
        return {upright(fromStd(node.print()))};
    }
}

Term TexWriter::numeralOf(const Number &magnitude)
{
    const QString printed = fromStd(magnitude.print(numberOptions()));
    const qsizetype mark = printed.indexOf(kExponentMark);
    if (mark < 0)
        return {groupedDigits(printed)};
    m_laidOut = true;
    const QString mantissa = printed.first(mark);
    const QString power = u"10^"_s + braced(groupedDigits(printed.sliced(mark + 1)));
    if (mantissa == u"1"_s)
        return {power, Binding::Power};
    return {groupedDigits(mantissa) + kTimes + power, Binding::Product};
}

Term TexWriter::negationOf(const MathStructure &magnitude)
{
    const Term term = termOf(magnitude);
    const bool needsBrackets = term.binding == Binding::Sum || term.binding == Binding::Negated;
    return {u'-' + (needsBrackets ? bracketed(term.tex) : term.tex), Binding::Negated};
}

Term TexWriter::sumOf(const MathStructure &sum)
{
    QString tex = termOf(sum[0]).tex;
    for (size_t index = 1; index < sum.size(); ++index) {
        const Term term = termOf(sum[index]);
        tex += term.binding == Binding::Negated ? term.tex : u'+' + term.tex;
    }
    return {tex, Binding::Sum};
}

Term TexWriter::productOf(const MathStructure &product)
{
    std::vector<MathStructure> numerator;
    std::vector<MathStructure> denominator;
    for (size_t index = 0; index < product.size(); ++index) {
        if (isReciprocal(product[index]))
            denominator.push_back(reciprocalOf(product[index]));
        else
            numerator.push_back(product[index]);
    }
    if (denominator.empty())
        return factorsOf(numerator);
    const Term over = factorsOf(numerator);
    const Term under = factorsOf(denominator);
    if (isUnitQuotient(product)) {
        const QString divisor = denominator.size() > 1 ? bracketed(under.tex) : under.tex;
        return {over.tex + u'/' + divisor, Binding::Product};
    }
    m_laidOut = true;
    return {u"\\frac"_s + braced(over.tex) + braced(under.tex), Binding::Stacked};
}

Term TexWriter::factorsOf(const std::vector<MathStructure> &factors)
{
    if (factors.empty())
        return {u"1"_s};
    if (factors.size() == 1)
        return termOf(factors.front());
    QString tex;
    for (size_t index = 0; index < factors.size(); ++index) {
        const Term factor = termOf(factors[index]);
        if (index > 0)
            tex += separatorBetween(factors[index - 1], factors[index]);
        const bool last = index + 1 == factors.size();
        tex += needsBracketsAsFactor(factor, last) ? bracketed(factor.tex) : factor.tex;
    }
    return {tex, Binding::Product};
}

Term TexWriter::powerOf(const MathStructure &power)
{
    m_laidOut = true;
    const Term base = termOf(power[0]);
    const QString baseTex = base.binding == Binding::Atom ? base.tex : bracketed(base.tex);
    return {baseTex + u'^' + braced(termOf(power[1]).tex), Binding::Power};
}

Term TexWriter::callOf(const MathStructure &call)
{
    const MathFunction &function = *call.function();
    if (call.size() < size_t(std::max(function.minargs(), 0)))
        return namedCallOf(call);
    const std::string &name = function.referenceName();
    if (name == "sqrt")
        return rootOf(call[0], QString());
    if (name == "cbrt")
        return rootOf(call[0], u"3"_s);
    if (name == "root")
        return rootOf(call[0], termOf(call[1]).tex);
    if (name == "abs")
        return {u"\\left|"_s + termOf(call[0]).tex + u"\\right|"_s};
    if (name == "floor")
        return {u"\\left\\lfloor "_s + termOf(call[0]).tex + u"\\right\\rfloor "_s};
    if (name == "ceil")
        return {u"\\left\\lceil "_s + termOf(call[0]).tex + u"\\right\\rceil "_s};
    if (name == "factorial")
        return factorialOf(call[0]);
    if (name == "comb" || name == "binomial")
        return binomialOf(call);
    if (name == "sum")
        return bigOperatorOf(call, u"\\sum"_s);
    if (name == "product")
        return bigOperatorOf(call, u"\\prod"_s);
    if (name == "integrate")
        return integralOf(call);
    if (name == "diff")
        return derivativeOf(call);
    if (name == "limit")
        return limitOf(call);
    if (name == "log")
        return logarithmOf(call);
    return namedCallOf(call);
}

Term TexWriter::namedCallOf(const MathStructure &call)
{
    const QString name = fromStd(call.function()->preferredDisplayName(true, false).name);
    const QString nameTex = operatorNames().contains(name) ? u'\\' + name : upright(name);
    QStringList arguments;
    for (size_t index = 0; index < shownArgumentCount(call); ++index)
        arguments += argumentTexts(call, index);
    return {nameTex + bracketed(arguments.join(u", "_s))};
}

QStringList TexWriter::argumentTexts(const MathStructure &call, size_t index)
{
    if (!isListArgument(call, index))
        return {termOf(call[index]).tex};
    QStringList elements;
    for (size_t element = 0; element < call[index].size(); ++element)
        elements += termOf(call[index][element]).tex;
    return elements;
}

Term TexWriter::rootOf(const MathStructure &radicand, const QString &degree)
{
    m_laidOut = true;
    const QString index = degree.isEmpty() ? QString() : u'[' + degree + u']';
    return {u"\\sqrt"_s + index + braced(termOf(radicand).tex), Binding::Stacked};
}

Term TexWriter::factorialOf(const MathStructure &operand)
{
    const Term term = termOf(operand);
    return {(term.binding == Binding::Atom ? term.tex : bracketed(term.tex)) + u'!'};
}

Term TexWriter::binomialOf(const MathStructure &call)
{
    m_laidOut = true;
    return {u"\\binom"_s + braced(termOf(call[0]).tex) + braced(termOf(call[1]).tex)};
}

Term TexWriter::bigOperatorOf(const MathStructure &call, const QString &sign)
{
    m_laidOut = true;
    const QString index = termOf(variableArgument(call, 3)).tex;
    const QString from = braced(index + u'=' + termOf(call[1]).tex);
    const QString to = braced(termOf(call[2]).tex);
    return {sign + u'_' + from + u'^' + to + u' ' + operandTex(call[0]), Binding::Prefix};
}

Term TexWriter::integralOf(const MathStructure &call)
{
    m_laidOut = true;
    if (namesVariable(call[1]) && isDefaultArgument(call, 2))
        return {u"\\int "_s + operandTex(call[0]) + differentialOf(call[1]), Binding::Prefix};
    QString sign = u"\\int"_s;
    if (!isDefaultArgument(call, 1))
        sign += u'_' + braced(termOf(call[1]).tex);
    if (!isDefaultArgument(call, 2))
        sign += u'^' + braced(termOf(call[2]).tex);
    const MathStructure variable = variableArgument(call, 3);
    return {sign + u' ' + operandTex(call[0]) + differentialOf(variable), Binding::Prefix};
}

Term TexWriter::derivativeOf(const MathStructure &call)
{
    m_laidOut = true;
    const QString variable = termOf(variableArgument(call, 1)).tex;
    const QString order = isDefaultArgument(call, 2) ? QString() : u'^' + braced(termOf(call[2]).tex);
    QString tex = u"\\frac{\\mathrm{d}"_s + order + u"}{\\mathrm{d}"_s + variable + order + u'}' +
                  operandTex(call[0]);
    if (isDefaultArgument(call, 3))
        return {tex, Binding::Prefix};
    const QString point = braced(variable + u'=' + termOf(call[3]).tex);
    return {u"\\left."_s + tex + u"\\right|_"_s + point, Binding::Prefix};
}

Term TexWriter::limitOf(const MathStructure &call)
{
    m_laidOut = true;
    QString approached = termOf(call[1]).tex;
    if (!isDefaultArgument(call, 3))
        approached = braced(approached) + (call[3].representsNegative() ? u"^{-}"_s : u"^{+}"_s);
    const QString variable = termOf(variableArgument(call, 2)).tex;
    return {u"\\lim_"_s + braced(variable + u"\\to "_s + approached) + u' ' + operandTex(call[0]),
            Binding::Prefix};
}

Term TexWriter::logarithmOf(const MathStructure &call)
{
    const QString argument = bracketed(termOf(call[0]).tex);
    if (isDefaultArgument(call, 1))
        return {u"\\ln"_s + argument};
    m_laidOut = true;
    return {u"\\log_"_s + braced(termOf(call[1]).tex) + argument};
}

Term TexWriter::matrixOf(const MathStructure &vector)
{
    m_laidOut = true;
    QStringList rows;
    if (vector.isMatrix()) {
        for (size_t row = 0; row < vector.size(); ++row)
            rows += rowTex(vector[row]);
    } else {
        rows += rowTex(vector);
    }
    return {u"\\begin{bmatrix}"_s + rows.join(u"\\\\"_s) + u"\\end{bmatrix}"_s};
}

QString TexWriter::rowTex(const MathStructure &row)
{
    QStringList cells;
    for (size_t cell = 0; cell < row.size(); ++cell)
        cells += termOf(row[cell]).tex;
    return cells.join(u'&');
}

Term TexWriter::comparisonOf(const MathStructure &comparison)
{
    return {termOf(comparison[0]).tex + comparisonSign(comparison.comparisonType()) +
                termOf(comparison[1]).tex,
            Binding::Sum};
}

Term TexWriter::symbolOf(const MathStructure &symbol)
{
    if (!isBlank(symbol))
        return {nameTex(fromStd(symbol.symbol()), false)};
    m_laidOut = true;
    return {u"\\square "_s};
}

QString TexWriter::operandTex(const MathStructure &operand)
{
    const Term term = termOf(operand);
    return term.binding == Binding::Sum ? bracketed(term.tex) : term.tex;
}

QString TexWriter::differentialOf(const MathStructure &variable)
{
    return kThinSpace + u"\\mathrm{d}"_s + termOf(variable).tex;
}

}

QString withBlanksQuoted(QString text)
{
    return text.replace(kBlank, kQuotedBlank);
}

Echo echoOf(const MathStructure &parsed, const std::string &conversion)
{
    TexWriter writer;
    QString tex = writer.termOf(parsed).tex;
    if (!conversion.empty())
        tex += u"\\;\\to\\;"_s + upright(fromStd(conversion).trimmed());
    return {tex, writer.laidOut()};
}
