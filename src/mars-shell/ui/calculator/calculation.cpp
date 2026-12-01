#include "calculation.h"

#include "brackets.h"
#include "request.h"
#include "resultforms.h"
#include "runtogetherunits.h"
#include "tex.h"
#include "unknownwords.h"

using namespace Qt::StringLiterals;

namespace {

struct Reshaping
{
    bool factors = false;
    bool partialFractions = false;
};

AngleUnit angleUnit(Engine::Angle angle)
{
    switch (angle) {
    case Engine::Angle::Degrees:
        return ANGLE_UNIT_DEGREES;
    case Engine::Angle::Radians:
        return ANGLE_UNIT_RADIANS;
    case Engine::Angle::Gradians:
        return ANGLE_UNIT_GRADIANS;
    }
    Q_UNREACHABLE();
}

EvaluationOptions evaluationOptions(Engine::Angle angle)
{
    EvaluationOptions options;
    options.parse_options.limit_implicit_multiplication = true;
    options.parse_options.angle_unit = angleUnit(angle);
    return options;
}

std::optional<QString> firstMessage(Calculator &calculator, MessageType least)
{
    for (CalculatorMessage *message = calculator.message(); message;
         message = calculator.nextMessage()) {
        if (message->type() >= least)
            return QString::fromStdString(message->message());
    }
    return std::nullopt;
}

bool dividesByZero(const MathStructure &value)
{
    if (value.isPower() && value[0].isZero() && value[1].representsNegative())
        return true;
    for (size_t child = 0; child < value.size(); ++child) {
        if (dividesByZero(value[child]))
            return true;
    }
    return false;
}

void reshape(MathStructure &value, Reshaping reshaping, const EvaluationOptions &options)
{
    if (reshaping.factors)
        value.integerFactorize();
    if (reshaping.partialFractions)
        value.expandPartialFractions(options);
}

Calculation failed(const QString &error, int position = -1)
{
    return {.failure = Failure{error, position}};
}

}

Calculation calculation(Calculator &calculator, const Request &request)
{
    if (const auto bracket = unbalancedBracket(request.text))
        return failed(bracket->problem, bracket->position);
    calculator.clearMessages();
    if (calculator.getPrecision() != request.precision)
        calculator.setPrecision(request.precision);
    EvaluationOptions evaluation = evaluationOptions(request.angle);
    PrintOptions printing = resultPrintOptions(request.numberFormat, request.decimals);
    std::string expression = calculator.unlocalizeExpression(
        withBlanksQuoted(request.text).toStdString(), evaluation.parse_options);
    std::string target;
    calculator.separateToExpression(expression, target, evaluation);
    MathStructure parsed = calculator.parse(expression, evaluation.parse_options);
    if (request.text.contains(kBlank))
        return {.tex = echoOf(parsed, target).tex};
    expandRunTogetherUnits(calculator, parsed, evaluation.parse_options);
    if (const auto unknown =
            firstUnknownWord(calculator, parsed, request.text, evaluation.parse_options))
        return failed(u"unknown: "_s + unknown->word, unknown->position);
    if (const auto problem = firstMessage(calculator, MESSAGE_WARNING))
        return failed(*problem);
    const Echo echo = echoOf(parsed, target);
    Reshaping reshaping;
    const std::string unitTarget =
        target.empty() ? target
                       : calculator.parseToExpression(target, evaluation, printing, nullptr,
                                                      nullptr, nullptr, &reshaping.factors,
                                                      &reshaping.partialFractions);
    MathStructure value = calculator.calculate(parsed, evaluation, unitTarget);
    if (const auto problem = firstMessage(calculator, MESSAGE_ERROR))
        return failed(*problem);
    if (dividesByZero(value))
        return failed(u"division by zero"_s);
    reshape(value, reshaping, evaluation);
    printing.allow_factorization = printing.allow_factorization || reshaping.factors;
    return {.value = value, .printing = printing, .tex = echo.worthShowing ? echo.tex : QString()};
}
