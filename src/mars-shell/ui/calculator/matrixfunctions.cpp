#include "matrixfunctions.h"

#include <libqalculate/qalculate.h>
#include <memory>

namespace {

const char *const kCategory = "Matrices & Vectors";

Argument *squareMatrix()
{
    auto *argument = new MatrixArgument();
    argument->setSquareDemanded(true);
    return argument;
}

MathStructure identity(size_t size)
{
    MathStructure matrix;
    matrix.setToIdentityMatrix(size);
    return matrix;
}

class TraceFunction : public MathFunction
{
public:
    TraceFunction()
        : MathFunction("trace", 1, 1, kCategory, "Trace")
    {
        setArgumentDefinition(1, squareMatrix());
    }
    explicit TraceFunction(const TraceFunction *function) { set(function); }
    ExpressionItem *copy() const override { return new TraceFunction(this); }

    int calculate(MathStructure &sum, const MathStructure &arguments,
                  const EvaluationOptions &) override
    {
        const MathStructure &matrix = arguments[0];
        sum = *matrix.getElement(1, 1);
        for (size_t diagonal = 2; diagonal <= matrix.rows(); ++diagonal)
            sum.add(*matrix.getElement(diagonal, diagonal), true);
        return 1;
    }
};

class MinorsFunction : public MathFunction
{
public:
    MinorsFunction()
        : MathFunction("minors", 1, 1, kCategory, "Minors")
    {
        setArgumentDefinition(1, squareMatrix());
    }
    explicit MinorsFunction(const MinorsFunction *function) { set(function); }
    ExpressionItem *copy() const override { return new MinorsFunction(this); }

    int calculate(MathStructure &minors, const MathStructure &arguments,
                  const EvaluationOptions &options) override
    {
        const MathStructure &matrix = arguments[0];
        minors = matrix;
        for (size_t row = 1; row <= matrix.rows(); ++row) {
            for (size_t column = 1; column <= matrix.columns(); ++column) {
                MathStructure minor;
                matrix.cofactor(row, column, minor, options);
                if ((row + column) % 2 == 1)
                    minor.negate();
                minors.setElement(minor, row, column);
            }
        }
        return 1;
    }
};

class LuFunction : public MathFunction
{
public:
    LuFunction()
        : MathFunction("lu", 1, 1, kCategory, "LU Decomposition")
    {
        setArgumentDefinition(1, squareMatrix());
    }
    explicit LuFunction(const LuFunction *function) { set(function); }
    ExpressionItem *copy() const override { return new LuFunction(this); }

    int calculate(MathStructure &factors, const MathStructure &arguments,
                  const EvaluationOptions &options) override
    {
        Factors lu{.lower = identity(arguments[0].rows()),
                   .upper = arguments[0],
                   .permutation = identity(arguments[0].rows())};
        for (size_t pivot = 1; pivot <= lu.upper.rows(); ++pivot) {
            const size_t pivotRow = firstNonZeroRow(lu.upper, pivot);
            if (pivotRow == 0)
                continue;
            lu.swapRows(pivot, pivotRow);
            eliminateBelow(lu, pivot, options);
        }
        factors.clearVector();
        factors.addChild(lu.lower);
        factors.addChild(lu.upper);
        factors.addChild(lu.permutation);
        return 1;
    }

private:
    struct Factors
    {
        MathStructure lower;
        MathStructure upper;
        MathStructure permutation;

        void swapRows(size_t pivot, size_t other)
        {
            if (pivot == other)
                return;
            upper.swapChildren(pivot, other);
            permutation.swapChildren(pivot, other);
            for (size_t column = 1; column < pivot; ++column) {
                const MathStructure kept = *lower.getElement(pivot, column);
                lower.setElement(*lower.getElement(other, column), pivot, column);
                lower.setElement(kept, other, column);
            }
        }
    };

    static size_t firstNonZeroRow(const MathStructure &matrix, size_t pivot)
    {
        for (size_t row = pivot; row <= matrix.rows(); ++row) {
            if (!matrix.getElement(row, pivot)->isZero())
                return row;
        }
        return 0;
    }

    static void eliminateBelow(Factors &lu, size_t pivot, const EvaluationOptions &options)
    {
        const MathStructure pivotValue = *lu.upper.getElement(pivot, pivot);
        for (size_t row = pivot + 1; row <= lu.upper.rows(); ++row) {
            MathStructure multiplier = *lu.upper.getElement(row, pivot);
            multiplier.calculateDivide(pivotValue, options);
            lu.lower.setElement(multiplier, row, pivot);
            for (size_t column = pivot; column <= lu.upper.columns(); ++column) {
                MathStructure scaled = *lu.upper.getElement(pivot, column);
                scaled.calculateMultiply(multiplier, options);
                MathStructure reduced = *lu.upper.getElement(row, column);
                reduced.calculateSubtract(scaled, options);
                lu.upper.setElement(reduced, row, column);
            }
        }
    }
};

class EigenvaluesFunction : public MathFunction
{
public:
    EigenvaluesFunction()
        : MathFunction("eigenvalues", 1, 1, kCategory, "Eigenvalues")
    {
        setArgumentDefinition(1, squareMatrix());
    }
    explicit EigenvaluesFunction(const EigenvaluesFunction *function) { set(function); }
    ExpressionItem *copy() const override { return new EigenvaluesFunction(this); }

    int calculate(MathStructure &eigenvalues, const MathStructure &arguments,
                  const EvaluationOptions &options) override
    {
        MathStructure lambda(m_lambda.get());
        MathStructure shift = identity(arguments[0].rows());
        shift.multiply(lambda);
        MathStructure shifted(arguments[0]);
        shifted.subtract(shift);
        shifted.eval(options);
        MathStructure characteristic;
        shifted.determinant(characteristic, options);
        MathFunction *solve = CALCULATOR->getFunctionById(FUNCTION_ID_SOLVE);
        MathStructure roots(solve, &characteristic, &lambda, nullptr);
        roots.eval(options);
        if (roots.containsFunction(solve)) {
            CALCULATOR->error(true, "eigenvalues: no exact roots for this matrix", nullptr);
            return 0;
        }
        if (!roots.isVector())
            roots.transform(STRUCT_VECTOR);
        eigenvalues.clearVector();
        for (size_t root = 0; root < roots.size(); ++root) {
            const size_t repeats = multiplicity(characteristic, lambda, roots[root], options);
            for (size_t copy = 0; copy < repeats; ++copy)
                eigenvalues.addChild(roots[root]);
        }
        return 1;
    }

private:
    static size_t multiplicity(const MathStructure &polynomial, const MathStructure &unknown,
                               const MathStructure &root, const EvaluationOptions &options)
    {
        size_t order = 1;
        MathStructure derivative(polynomial);
        while (true) {
            derivative.differentiate(unknown, options);
            MathStructure atRoot(derivative);
            atRoot.replace(unknown, root);
            atRoot.eval(options);
            if (!atRoot.isZero())
                return order;
            ++order;
        }
    }

    static std::unique_ptr<UnknownVariable> complexUnknown()
    {
        auto unknown = std::make_unique<UnknownVariable>("", "eigenvalue");
        auto *assumptions = new Assumptions();
        assumptions->setType(ASSUMPTION_TYPE_NUMBER);
        unknown->setAssumptions(assumptions);
        return unknown;
    }

    std::unique_ptr<UnknownVariable> m_lambda = complexUnknown();
};

}

void addMatrixFunctions(Calculator &calculator)
{
    calculator.addFunction(new TraceFunction());
    calculator.addFunction(new MinorsFunction());
    calculator.addFunction(new LuFunction());
    calculator.addFunction(new EigenvaluesFunction());
}
