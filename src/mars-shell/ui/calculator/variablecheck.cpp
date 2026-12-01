#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTest>

#include "enginecheck.h"
#include "matrixdraft.h"
#include "memoryname.h"

using namespace Qt::StringLiterals;

class VariableCheck : public EngineCheck
{
    Q_OBJECT
public:
    using EngineCheck::EngineCheck;

private Q_SLOTS:
    void storesAns();
    void storesAMatrix();
    void qalcSeesStoredVariables();
    void memoryFollowsAns();
    void memoryTakesAWholeExpression();
    void memoryAtZeroIsNotShown();
    void storesADrawnGrid();
    void storesADrawnRow();
    void refusesATakenName();
    void deletesAVariable();
    void deletingMClearsTheMemory();
    void leavesABuiltInVariable();

private:
    bool stored(const QString &name, const QString &expression);
    bool deleted(const QString &name);
    QVariant listed(const QString &name, int role) const;
    static QString qalcAnswer(const QString &expression);
};

bool VariableCheck::stored(const QString &name, const QString &expression)
{
    QSignalSpy stores(&m_engine, &Engine::stored);
    QSignalSpy failures(&m_engine, &Engine::storeFailed);
    m_engine.store(name, expression);
    return QTest::qWaitFor([&] { return !stores.isEmpty() || !failures.isEmpty(); },
                           kAnswerWait) &&
           failures.isEmpty() && stores.first().first().toString() == name;
}

bool VariableCheck::deleted(const QString &name)
{
    m_engine.deleteVariable(name);
    return QTest::qWaitFor([&] { return !m_engine.variables()->names().contains(name); },
                           kAnswerWait);
}

QString VariableCheck::qalcAnswer(const QString &expression)
{
    QProcess process;
    process.start(u"qalc"_s, {u"-t"_s, expression});
    process.waitForFinished();
    return QString::fromUtf8(process.readAllStandardOutput()).trimmed();
}

QVariant VariableCheck::listed(const QString &name, int role) const
{
    const VariableList *variables = m_engine.variables();
    for (int row = 0; row < variables->rowCount(); ++row) {
        const QModelIndex index = variables->index(row);
        if (index.data(VariableList::NameRole).toString() == name)
            return index.data(role);
    }
    return {};
}

void VariableCheck::storesAns()
{
    QCOMPARE(committed(u"6*7"_s).result, u"42"_s);
    QVERIFY(m_engine.freeLetters().contains(u"X"_s));
    QVERIFY(stored(u"X"_s, u"Ans"_s));
    QCOMPARE(listed(u"X"_s, VariableList::ValueRole).toString(), u"42"_s);
    QVERIFY(!m_engine.freeLetters().contains(u"X"_s));
    QCOMPARE(committed(u"X+1"_s).result, u"43"_s);
    QVERIFY(stored(u"X"_s, u"7"_s));
    QCOMPARE(listed(u"X"_s, VariableList::ValueRole).toString(), u"7"_s);
    QCOMPARE(committed(u"X+1"_s).result, u"8"_s);
}

void VariableCheck::storesAMatrix()
{
    QVERIFY(stored(u"Y"_s, u"[1/2 2;3 4]"_s));
    QCOMPARE(listed(u"Y"_s, VariableList::RowsRole).toInt(), 2);
    QCOMPARE(listed(u"Y"_s, VariableList::ColumnsRole).toInt(), 2);
    QCOMPARE(listed(u"Y"_s, VariableList::CellsRole).toStringList(),
             (QStringList{u"1/2"_s, u"2"_s, u"3"_s, u"4"_s}));
    QCOMPARE(committed(u"det(Y)"_s).result, u"−4"_s);
}

void VariableCheck::qalcSeesStoredVariables()
{
    QVERIFY2(!QStandardPaths::findExecutable(u"qalc"_s).isEmpty(),
             "qalc is a declared package dependency");
    QVERIFY(stored(u"Z"_s, u"40+2"_s));
    QCOMPARE(qalcAnswer(u"Z"_s), u"42"_s);
}

void VariableCheck::memoryFollowsAns()
{
    QCOMPARE(m_engine.memory(), QString());
    QSignalSpy changes(&m_engine, &Engine::variablesChanged);
    committed(u"5"_s);
    m_engine.addToMemory(u"Ans"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"5"_s; }, kAnswerWait));
    committed(u"3"_s);
    m_engine.addToMemory(u"Ans"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"8"_s; }, kAnswerWait));
    m_engine.subtractFromMemory(u"Ans"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"5"_s; }, kAnswerWait));
    QCOMPARE(committed(u"M*2"_s).result, u"10"_s);
}

void VariableCheck::memoryTakesAWholeExpression()
{
    QVERIFY(stored(u"M"_s, u"10"_s));
    m_engine.subtractFromMemory(u"2+3"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"5"_s; }, kAnswerWait));
    m_engine.addToMemory(u"−2×3"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"−1"_s; }, kAnswerWait));
}

void VariableCheck::memoryAtZeroIsNotShown()
{
    QVERIFY(stored(u"M"_s, u"4"_s));
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"4"_s; }, kAnswerWait));
    m_engine.subtractFromMemory(u"8÷2"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory().isEmpty(); }, kAnswerWait));
    QCOMPARE(committed(u"M+1"_s).result, u"1"_s);
}

void VariableCheck::storesADrawnGrid()
{
    MatrixDraft draft;
    draft.reset(3, 3, {u"1/2"_s, u"2"_s, {}, {}, u"4"_s, {}, {}, {}, {}});
    QVERIFY(stored(u"Q"_s, draft.expression()));
    QCOMPARE(listed(u"Q"_s, VariableList::RowsRole).toInt(), 2);
    QCOMPARE(listed(u"Q"_s, VariableList::ColumnsRole).toInt(), 2);
    QCOMPARE(listed(u"Q"_s, VariableList::CellsRole).toStringList(),
             (QStringList{u"1/2"_s, u"2"_s, u"0"_s, u"4"_s}));
    QCOMPARE(committed(u"det(Q)"_s).result, u"2"_s);
}

void VariableCheck::storesADrawnRow()
{
    MatrixDraft draft;
    draft.reset(1, 3, {u"1"_s, u"2"_s, u"3"_s});
    QVERIFY(stored(u"O"_s, draft.expression()));
    QCOMPARE(listed(u"O"_s, VariableList::RowsRole).toInt(), 1);
    QCOMPARE(listed(u"O"_s, VariableList::ColumnsRole).toInt(), 3);
    QCOMPARE(committed(u"transpose(O)"_s).rows, 3);
}

void VariableCheck::refusesATakenName()
{
    QVERIFY(!m_engine.freeLetters().contains(u"A"_s));
    QSignalSpy failures(&m_engine, &Engine::storeFailed);
    m_engine.store(u"A"_s, u"1"_s);
    QVERIFY(failures.wait(kAnswerWait));
    const QList<QVariant> failure = failures.takeFirst();
    QCOMPARE(failure.at(0).toString(), u"A"_s);
    QCOMPARE(failure.at(1).toString(), u"“A” is already taken"_s);
    QCOMPARE(committed(u"2\u202fA"_s).result, u"2\u202fA"_s);
}

void VariableCheck::deletesAVariable()
{
    QVERIFY(stored(u"bonus"_s, u"37"_s));
    QCOMPARE(committed(u"bonus+1"_s).result, u"38"_s);
    QCOMPARE(qalcAnswer(u"bonus"_s), u"37"_s);
    QVERIFY(deleted(u"bonus"_s));
    QCOMPARE(committed(u"bonus+1"_s).error, u"unknown: bonus"_s);
    QCOMPARE_NE(qalcAnswer(u"bonus"_s), u"37"_s);
}

void VariableCheck::deletingMClearsTheMemory()
{
    QVERIFY(stored(u"M"_s, u"6"_s));
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"6"_s; }, kAnswerWait));
    QVERIFY(deleted(kMemoryName));
    QCOMPARE(m_engine.memory(), QString());
    QVERIFY(m_engine.freeLetters().contains(kMemoryName));
    m_engine.addToMemory(u"2"_s);
    QVERIFY(QTest::qWaitFor([&] { return m_engine.memory() == u"2"_s; }, kAnswerWait));
}

void VariableCheck::leavesABuiltInVariable()
{
    m_engine.deleteVariable(u"pi"_s);
    QCOMPARE(committed(u"round(pi)"_s).result, u"3"_s);
}

std::unique_ptr<QObject> variableCheck(Engine &engine)
{
    return std::make_unique<VariableCheck>(engine);
}

#include "variablecheck.moc"
