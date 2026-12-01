#include "resultforms.h"

#include <libqalculate/qalculate.h>

namespace {

constexpr qsizetype kLongestShortExact = 20;

struct Printed
{
    QString text;
    bool approximate = false;
};

int smallestExponent(Engine::NumberFormat numberFormat)
{
    switch (numberFormat) {
    case Engine::NumberFormat::Normal:
        return EXP_PRECISION;
    case Engine::NumberFormat::Fixed:
        return EXP_NONE;
    case Engine::NumberFormat::Scientific:
        return EXP_PURE;
    case Engine::NumberFormat::Engineering:
        return EXP_BASE_3;
    }
    Q_UNREACHABLE();
}

PrintOptions fractionOptions(PrintOptions options)
{
    options.number_fraction_format = FRACTION_FRACTIONAL;
    options.spacious = false;
    return options;
}

Printed printed(const MathStructure &value, PrintOptions options)
{
    bool approximate = false;
    options.is_approximate = &approximate;
    MathStructure formatted(value);
    formatted.format(options);
    const QString text = QString::fromStdString(formatted.print(options));
    return {text, approximate};
}

bool holdsNoVector(const MathStructure &value)
{
    for (size_t index = 0; index < value.size(); ++index) {
        if (value[index].isVector())
            return false;
    }
    return true;
}

bool isGrid(const MathStructure &value)
{
    if (!value.isMatrix())
        return false;
    for (size_t row = 0; row < value.size(); ++row) {
        if (!holdsNoVector(value[row]))
            return false;
    }
    return true;
}

bool isRow(const MathStructure &value)
{
    return value.isVector() && value.size() > 0 && holdsNoVector(value);
}

Grid rowOf(const MathStructure &value, const PrintOptions &options)
{
    Grid grid{.rows = 1, .columns = int(value.size())};
    for (size_t column = 0; column < value.size(); ++column)
        grid.cells.append(printed(value[column], options).text);
    return grid;
}

}

PrintOptions resultPrintOptions(Engine::NumberFormat numberFormat, int decimals)
{
    PrintOptions options;
    options.use_unicode_signs = UNICODE_SIGNS_ON;
    options.digit_grouping = DIGIT_GROUPING_STANDARD;
    options.interval_display = INTERVAL_DISPLAY_SIGNIFICANT_DIGITS;
    options.multiplication_sign = MULTIPLICATION_SIGN_X;
    options.division_sign = DIVISION_SIGN_SLASH;
    options.exp_display = EXP_POWER_OF_10;
    options.min_exp = smallestExponent(numberFormat);
    options.base_display = BASE_DISPLAY_NORMAL;
    options.spell_out_logical_operators = true;
    if (numberFormat == Engine::NumberFormat::Fixed) {
        options.use_min_decimals = true;
        options.use_max_decimals = true;
        options.min_decimals = decimals;
        options.max_decimals = decimals;
    }
    return options;
}

ResultForms resultForms(const MathStructure &value, const PrintOptions &options)
{
    const Printed result = printed(value, options);
    ResultForms forms{.result = result.text, .approximate = result.approximate};
    if (!result.approximate)
        return forms;
    const Printed exact = printed(value, fractionOptions(options));
    if (!exact.approximate && exact.text.size() <= kLongestShortExact)
        forms.exact = exact.text;
    return forms;
}

Grid gridOf(const MathStructure &value, const PrintOptions &options)
{
    if (isRow(value))
        return rowOf(value, options);
    if (!isGrid(value))
        return {};
    Grid grid{.rows = int(value.rows()), .columns = int(value.columns())};
    for (size_t row = 1; row <= value.rows(); ++row) {
        for (size_t column = 1; column <= value.columns(); ++column)
            grid.cells.append(printed(*value.getElement(row, column), options).text);
    }
    return grid;
}

PrintOptions editablePrintOptions()
{
    PrintOptions options;
    options.number_fraction_format = FRACTION_FRACTIONAL;
    options.spacious = false;
    return options;
}
