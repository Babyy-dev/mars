#include "runtogetherunits.h"

#include <libqalculate/qalculate.h>
#include <optional>
#include <string>

namespace {

std::string spelledOut(const MathStructure &units)
{
    std::string spelling;
    for (size_t factor = 0; factor < units.size(); ++factor)
        spelling += units[factor].print();
    return spelling;
}

bool isUnitsOnly(const MathStructure &product)
{
    if (!product.isMultiplication())
        return false;
    for (size_t factor = 0; factor < product.size(); ++factor) {
        if (!product[factor].isUnit())
            return false;
    }
    return true;
}

std::optional<MathStructure> unitsRunTogether(Calculator &calculator, const std::string &word,
                                              ParseOptions options)
{
    options.limit_implicit_multiplication = false;
    calculator.beginTemporaryStopMessages();
    MathStructure split = calculator.parse(word, options);
    calculator.endTemporaryStopMessages();
    if (!isUnitsOnly(split) || spelledOut(split) != word)
        return std::nullopt;
    return split;
}

}

void expandRunTogetherUnits(Calculator &calculator, MathStructure &parsed,
                            const ParseOptions &options)
{
    if (parsed.isSymbolic()) {
        if (const auto units = unitsRunTogether(calculator, parsed.symbol(), options))
            parsed.set(*units);
        return;
    }
    for (size_t child = 0; child < parsed.size(); ++child)
        expandRunTogetherUnits(calculator, parsed[child], options);
}
