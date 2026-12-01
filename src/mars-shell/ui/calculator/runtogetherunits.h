#pragma once

class Calculator;
class MathStructure;
struct ParseOptions;

void expandRunTogetherUnits(Calculator &calculator, MathStructure &parsed,
                            const ParseOptions &options);
