#include <QTest>

#include "enginecheck.h"

using namespace Qt::StringLiterals;

class MatrixCheck : public EngineCheck
{
    Q_OBJECT
public:
    using EngineCheck::EngineCheck;

private Q_SLOTS:
    void resultFillsTheGrid();
    void matrixOperations_data();
    void matrixOperations();
    void squareOnly();
};

void MatrixCheck::resultFillsTheGrid()
{
    const Answer answer = committed(u"transpose([1 2 3;4 5 6])"_s);
    QCOMPARE(answer.rows, 3);
    QCOMPARE(answer.columns, 2);
    QCOMPARE(answer.cells, (QStringList{u"1"_s, u"4"_s, u"2"_s, u"5"_s, u"3"_s, u"6"_s}));
    const Answer inverse = committed(u"inverse([1 2;3 4])"_s);
    QCOMPARE(inverse.cells, (QStringList{u"−2"_s, u"1"_s, u"1.5"_s, u"−0.5"_s}));
    QCOMPARE(committed(u"det([1 2;3 4])"_s).rows, 0);
}

void MatrixCheck::matrixOperations_data()
{
    QTest::addColumn<QString>("typed");
    QTest::addColumn<QString>("result");

    QTest::newRow("determinant") << u"det([1 2;3 4])"_s << u"−2"_s;
    QTest::newRow("determinant 3x3") << u"det([1 2 3;4 5 6;7 8 10])"_s << u"−3"_s;
    QTest::newRow("determinant singular") << u"det([1 2;2 4])"_s << u"0"_s;
    QTest::newRow("product order matters") << u"[5 6;7 8]*[1 2;3 4]"_s << u"[23  34; 31  46]"_s;
    QTest::newRow("cofactor sign") << u"cofactor([1 2;3 4];1;2)"_s << u"−3"_s;
    QTest::newRow("product") << u"[1 2;3 4]*[5 6;7 8]"_s << u"[19  22; 43  50]"_s;
    QTest::newRow("identity") << u"identity(2)"_s << u"[1  0; 0  1]"_s;
    QTest::newRow("cofactor") << u"cofactor([1 2;3 4];1;1)"_s << u"4"_s;
    QTest::newRow("rref") << u"rref([1 2 3;4 5 6;7 8 9])"_s << u"[1  0  −1; 0  1  2; 0  0  0]"_s;
    QTest::newRow("rank 2x2") << u"rk([1 2;3 4])"_s << u"2"_s;
    QTest::newRow("rank 3x3") << u"rk([1 2 3;4 5 6;7 8 9])"_s << u"2"_s;
    QTest::newRow("trace 2x2") << u"trace([1 2;3 4])"_s << u"5"_s;
    QTest::newRow("trace 3x3") << u"trace([1 2 3;4 5 6;7 8 10])"_s << u"16"_s;
    QTest::newRow("minors 2x2") << u"minors([1 2;3 4])"_s << u"[4  3; 2  1]"_s;
    QTest::newRow("minors 3x3")
        << u"minors([1 2 3;4 5 6;7 8 10])"_s << u"[2  −2  −3; −4  −11  −6; −3  −6  −3]"_s;
    QTest::newRow("lu 2x2") << u"lu([4 3;6 3])"_s
                            << u"([1  0; 1.5  1], [4  3; 0  −1.5], [1  0; 0  1])"_s;
    QTest::newRow("lu with a row swap")
        << u"lu([0 1;1 0])"_s << u"([1  0; 0  1], [1  0; 0  1], [0  1; 1  0])"_s;
    QTest::newRow("lu 3x3")
        << u"lu([1 2 3;4 5 6;7 8 10])"_s
        << u"([1  0  0; 4  1  0; 7  2  1], [1  2  3; 0  −3  −6; 0  0  1], [1  0  0; 0  1  0; 0  0  1])"_s;
    QTest::newRow("lu with a swap at the first pivot")
        << u"lu([0 2 1;1 1 1;2 1 3])"_s
        << u"([1  0  0; 0  1  0; 2  −0.5  1], [1  1  1; 0  2  1; 0  0  1.5], [0  1  0; 1  0  0; 0  0  1])"_s;
    QTest::newRow("lu with a swap at the second pivot")
        << u"lu([1 1 1;2 2 5;4 6 8])"_s
        << u"([1  0  0; 4  1  0; 2  0  1], [1  1  1; 0  2  4; 0  0  3], [1  0  0; 0  0  1; 0  1  0])"_s;
    QTest::newRow("eigenvalues 2x2") << u"eigenvalues([2 1;1 2])"_s << u"[3  1]"_s;
    QTest::newRow("eigenvalues 3x3") << u"eigenvalues([2 0 0;0 3 4;0 4 9])"_s << u"[1  2  11]"_s;
    QTest::newRow("eigenvalues of a triangle") << u"eigenvalues([2 1;0 3])"_s << u"[3  2]"_s;
    QTest::newRow("repeated eigenvalue") << u"eigenvalues([2 0;0 2])"_s << u"[2  2]"_s;
    QTest::newRow("complex eigenvalues") << u"eigenvalues([0 -1;1 0])"_s << u"[i  −i]"_s;
    QTest::newRow("complex eigenvalues of a cubic")
        << u"eigenvalues([0 -1 0;1 0 0;0 0 2])"_s << u"[i  −i  2]"_s;
}

void MatrixCheck::matrixOperations()
{
    QFETCH(QString, typed);
    QFETCH(QString, result);
    const Answer answer = committed(typed);
    QCOMPARE(answer.error, QString());
    QCOMPARE(answer.result, result);
}

void MatrixCheck::squareOnly()
{
    QCOMPARE(committed(u"trace([1 2 3;4 5 6])"_s).error,
             u"Argument 1 in trace() must be a square matrix."_s);
}

std::unique_ptr<QObject> matrixCheck(Engine &engine)
{
    return std::make_unique<MatrixCheck>(engine);
}

#include "matrixcheck.moc"
