#include <QSignalSpy>
#include <QTest>

#include "matrixdraft.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

constexpr int kSide = MatrixDraft::kLargestSide;

int at(const MatrixDraft &draft, int row, int column)
{
    return row * draft.columns() + column;
}

}

class MatrixDraftCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void startsAsOneEmptyCell();
    void resetKeepsEveryCellInItsPlace();
    void resetPadsMissingCells();
    void tabAlongTheFirstRowAddsColumns();
    void tabOnALaterRowWrapsToTheNextRow();
    void tabInTheLastCellAddsARow();
    void firstRowStopsGrowingAtTheLargestSide();
    void tabInAFullGridWrapsToTheFirstCell();
    void backtabWrapsBackwards();
    void enterGoesToTheStartOfTheNextRow();
    void enterOnTheLastRowAddsARow();
    void enterOnAnEmptyLastRowFinishes();
    void enterOnAFullGridFinishes();
    void arrowsMoveFreelyButStopAtTheEdges();
    void writingChangesOnlyItsCell();
    void sideArrowsLeaveACellOnlyFromItsEdge();
    void controlEnterFinishesAnywhere();
    void otherKeysAreLeftToTheCell();
    void expression_data();
    void expression();
};

void MatrixDraftCheck::startsAsOneEmptyCell()
{
    MatrixDraft draft;
    draft.reset(3, 3, {u"1"_s});
    draft.clear();
    QCOMPARE(draft.rows(), 1);
    QCOMPARE(draft.columns(), 1);
    QCOMPARE(draft.cells(), QStringList{QString()});
    QCOMPARE(draft.cursor(), 0);
}

void MatrixDraftCheck::resetKeepsEveryCellInItsPlace()
{
    MatrixDraft draft;
    const QStringList cells = {u"1"_s, u"2"_s, u"3"_s, u"4"_s, u"5"_s, u"6"_s};
    draft.reset(2, 3, cells);
    QCOMPARE(draft.rows(), 2);
    QCOMPARE(draft.columns(), 3);
    QCOMPARE(draft.cells(), cells);
    draft.place(5);
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 2);
}

void MatrixDraftCheck::resetPadsMissingCells()
{
    MatrixDraft draft;
    draft.reset(2, 2, {u"7"_s});
    QCOMPARE(draft.cells(), (QStringList{u"7"_s, {}, {}, {}}));
}

void MatrixDraftCheck::tabAlongTheFirstRowAddsColumns()
{
    MatrixDraft draft;
    draft.clear();
    QSignalSpy reshaped(&draft, &MatrixDraft::shapeChanged);
    draft.write(0, u"1"_s);
    draft.tab();
    draft.write(draft.cursor(), u"2"_s);
    draft.tab();
    QCOMPARE(draft.columns(), 3);
    QCOMPARE(draft.rows(), 1);
    QCOMPARE(draft.cursor(), 2);
    QCOMPARE(draft.cells(), (QStringList{u"1"_s, u"2"_s, {}}));
    QCOMPARE(reshaped.size(), 2);
}

void MatrixDraftCheck::tabOnALaterRowWrapsToTheNextRow()
{
    MatrixDraft draft;
    draft.reset(3, 2, {});
    draft.place(at(draft, 1, 1));
    draft.tab();
    QCOMPARE(draft.row(), 2);
    QCOMPARE(draft.column(), 0);
    QCOMPARE(draft.columns(), 2);
}

void MatrixDraftCheck::tabInTheLastCellAddsARow()
{
    MatrixDraft draft;
    draft.reset(2, 2, {});
    draft.place(at(draft, 1, 1));
    draft.tab();
    QCOMPARE(draft.rows(), 3);
    QCOMPARE(draft.columns(), 2);
    QCOMPARE(draft.row(), 2);
    QCOMPARE(draft.column(), 0);
}

void MatrixDraftCheck::firstRowStopsGrowingAtTheLargestSide()
{
    MatrixDraft draft;
    draft.reset(1, kSide, {});
    draft.place(kSide - 1);
    draft.tab();
    QCOMPARE(draft.columns(), kSide);
    QCOMPARE(draft.rows(), 2);
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 0);
}

void MatrixDraftCheck::tabInAFullGridWrapsToTheFirstCell()
{
    MatrixDraft draft;
    draft.reset(kSide, kSide, {});
    draft.place(kSide * kSide - 1);
    draft.tab();
    QCOMPARE(draft.cursor(), 0);
    QCOMPARE(draft.rows(), kSide);
    QCOMPARE(draft.columns(), kSide);
}

void MatrixDraftCheck::backtabWrapsBackwards()
{
    MatrixDraft draft;
    draft.reset(2, 3, {});
    draft.place(at(draft, 1, 0));
    draft.backtab();
    QCOMPARE(draft.row(), 0);
    QCOMPARE(draft.column(), 2);
    draft.place(0);
    draft.backtab();
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 2);
    QCOMPARE(draft.columns(), 3);
}

void MatrixDraftCheck::enterGoesToTheStartOfTheNextRow()
{
    MatrixDraft draft;
    draft.reset(3, 3, {});
    draft.place(at(draft, 0, 2));
    draft.enter();
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 0);
    QCOMPARE(draft.rows(), 3);
}

void MatrixDraftCheck::enterOnTheLastRowAddsARow()
{
    MatrixDraft draft;
    QSignalSpy finished(&draft, &MatrixDraft::finished);
    draft.clear();
    draft.enter();
    QCOMPARE(draft.rows(), 2);
    QCOMPARE(draft.row(), 1);
    draft.write(draft.cursor(), u"3"_s);
    draft.enter();
    QCOMPARE(draft.rows(), 3);
    QVERIFY(finished.isEmpty());
}

void MatrixDraftCheck::enterOnAnEmptyLastRowFinishes()
{
    MatrixDraft draft;
    QSignalSpy finished(&draft, &MatrixDraft::finished);
    draft.reset(2, 2, {u"1"_s, u"2"_s, u" "_s, {}});
    draft.place(at(draft, 1, 1));
    draft.enter();
    QCOMPARE(finished.size(), 1);
    QCOMPARE(draft.rows(), 2);
}

void MatrixDraftCheck::enterOnAFullGridFinishes()
{
    MatrixDraft draft;
    QSignalSpy finished(&draft, &MatrixDraft::finished);
    draft.reset(kSide, 1, QStringList(kSide, u"1"_s));
    draft.place(kSide - 1);
    draft.enter();
    QCOMPARE(finished.size(), 1);
    QCOMPARE(draft.rows(), kSide);
}

void MatrixDraftCheck::arrowsMoveFreelyButStopAtTheEdges()
{
    MatrixDraft draft;
    draft.reset(2, 3, {});
    draft.move(-1, -1);
    QCOMPARE(draft.cursor(), 0);
    draft.move(1, 2);
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 2);
    draft.move(1, 1);
    QCOMPARE(draft.row(), 1);
    QCOMPARE(draft.column(), 2);
    draft.move(-1, 0);
    QCOMPARE(draft.row(), 0);
    QCOMPARE(draft.column(), 2);
    QCOMPARE(draft.rows(), 2);
    QCOMPARE(draft.columns(), 3);
}

void MatrixDraftCheck::writingChangesOnlyItsCell()
{
    MatrixDraft draft;
    draft.reset(2, 2, {u"1"_s, u"2"_s, u"3"_s, u"4"_s});
    QSignalSpy changes(&draft, &MatrixDraft::cellsChanged);
    draft.write(2, u"9"_s);
    draft.write(2, u"9"_s);
    QCOMPARE(draft.cells(), (QStringList{u"1"_s, u"2"_s, u"9"_s, u"4"_s}));
    QCOMPARE(changes.size(), 1);
}

void MatrixDraftCheck::sideArrowsLeaveACellOnlyFromItsEdge()
{
    MatrixDraft draft;
    draft.reset(2, 3, {});
    draft.place(1);
    QVERIFY(!draft.typed(Qt::Key_Left, Qt::NoModifier, false, true));
    QVERIFY(!draft.typed(Qt::Key_Right, Qt::NoModifier, true, false));
    QCOMPARE(draft.cursor(), 1);
    QVERIFY(draft.typed(Qt::Key_Right, Qt::NoModifier, false, true));
    QCOMPARE(draft.cursor(), 2);
    QVERIFY(draft.typed(Qt::Key_Left, Qt::NoModifier, true, false));
    QCOMPARE(draft.cursor(), 1);
    QVERIFY(draft.typed(Qt::Key_Down, Qt::NoModifier, false, false));
    QCOMPARE(draft.cursor(), 4);
}

void MatrixDraftCheck::controlEnterFinishesAnywhere()
{
    MatrixDraft draft;
    QSignalSpy finished(&draft, &MatrixDraft::finished);
    draft.reset(3, 3, {u"1"_s});
    QVERIFY(draft.typed(Qt::Key_Return, Qt::ControlModifier, true, true));
    QCOMPARE(finished.size(), 1);
    QCOMPARE(draft.cursor(), 0);
    QVERIFY(draft.typed(Qt::Key_Enter, Qt::NoModifier, true, true));
    QCOMPARE(finished.size(), 1);
    QCOMPARE(draft.row(), 1);
}

void MatrixDraftCheck::otherKeysAreLeftToTheCell()
{
    MatrixDraft draft;
    draft.clear();
    for (const int key : {int(Qt::Key_1), int(Qt::Key_Minus), int(Qt::Key_Backspace),
                          int(Qt::Key_Escape), int(Qt::Key_Home)})
        QVERIFY(!draft.typed(key, Qt::NoModifier, true, true));
    QCOMPARE(draft.rows(), 1);
    QCOMPARE(draft.columns(), 1);
}

void MatrixDraftCheck::expression_data()
{
    QTest::addColumn<int>("rows");
    QTest::addColumn<int>("columns");
    QTest::addColumn<QStringList>("cells");
    QTest::addColumn<QString>("expression");

    QTest::newRow("full grid") << 2 << 2 << QStringList{u"1"_s, u"2"_s, u"3"_s, u"4"_s}
                               << u"[[(1), (2)], [(3), (4)]]"_s;
    QTest::newRow("an empty cell inside is zero")
        << 2 << 2 << QStringList{u"1"_s, {}, u"3"_s, u"4"_s} << u"[[(1), (0)], [(3), (4)]]"_s;
    QTest::newRow("trailing empty row and column are dropped")
        << 3 << 3 << QStringList{u"1"_s, u"2"_s, {}, u"3"_s, u"4"_s, {}, {}, {}, {}}
        << u"[[(1), (2)], [(3), (4)]]"_s;
    QTest::newRow("a longer later row keeps its column")
        << 2 << 3 << QStringList{u"1"_s, {}, {}, u"2"_s, u"3"_s, u"4"_s}
        << u"[[(1), (0), (0)], [(2), (3), (4)]]"_s;
    QTest::newRow("an empty middle row is zeros")
        << 3 << 1 << QStringList{u"1"_s, {}, u"3"_s} << u"[[(1)], [(0)], [(3)]]"_s;
    QTest::newRow("one row stays a matrix row") << 1 << 2 << QStringList{u"1"_s, u"2"_s}
                                                << u"[[(1), (2)]]"_s;
    QTest::newRow("cells are expressions kept whole")
        << 1 << 2 << QStringList{u"1/2"_s, u" 2+3 "_s} << u"[[(1/2), (2+3)]]"_s;
    QTest::newRow("all empty is nothing") << 2 << 2 << QStringList{{}, u"  "_s, {}, {}}
                                          << QString();
}

void MatrixDraftCheck::expression()
{
    QFETCH(int, rows);
    QFETCH(int, columns);
    QFETCH(QStringList, cells);
    QFETCH(QString, expression);
    MatrixDraft draft;
    draft.reset(rows, columns, cells);
    QCOMPARE(draft.expression(), expression);
}

std::unique_ptr<QObject> matrixDraftCheck()
{
    return std::make_unique<MatrixDraftCheck>();
}

#include "matrixdraftcheck.moc"
