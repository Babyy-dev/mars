#include <QSignalSpy>
#include <QTest>
#include <optional>

#include "enginecheck.h"

using namespace Qt::StringLiterals;

class WordCheck : public EngineCheck
{
    Q_OBJECT
public:
    using EngineCheck::EngineCheck;

private Q_SLOTS:
    void initTestCase();
    void listsUnitsConstantsAndFunctions();
    void leavesOutAnsAndUnknowns();
    void aStoredVariableComesFirst();
    void currencyAnswersCarryTheirRatesDate();

private:
    std::optional<Word> named(const QString &name) const;
};

void WordCheck::initTestCase()
{
    QVERIFY(QTest::qWaitFor([&] { return !m_engine.vocabulary()->words().isEmpty(); },
                            kAnswerWait));
}

std::optional<Word> WordCheck::named(const QString &name) const
{
    for (const Word &word : m_engine.vocabulary()->words()) {
        if (word.names.contains(name))
            return word;
    }
    return std::nullopt;
}

void WordCheck::listsUnitsConstantsAndFunctions()
{
    const std::optional<Word> foot = named(u"feet"_s);
    QVERIFY(foot);
    QCOMPARE(foot->kind, Words::Kind::Unit);
    QCOMPARE(foot->names.constFirst(), u"ft"_s);
    QCOMPARE(foot->title, u"Foot"_s);
    QCOMPARE(foot->category, u"Length"_s);
    QCOMPARE(named(u"planck"_s).value_or(Word{}).kind, Words::Kind::Constant);
    QCOMPARE(named(u"sin"_s).value_or(Word{}).kind, Words::Kind::Function);
    QCOMPARE(named(u"trace"_s).value_or(Word{}).kind, Words::Kind::Function);
}

void WordCheck::leavesOutAnsAndUnknowns()
{
    QVERIFY(!named(u"ans"_s));
    QVERIFY(!named(u"Ans"_s));
    QVERIFY(!named(u"x"_s));
}

void WordCheck::aStoredVariableComesFirst()
{
    QVERIFY(named(u"watt"_s));
    m_engine.store(u"wage"_s, u"12"_s);
    QVERIFY(QTest::qWaitFor([&] { return named(u"wage"_s).has_value(); }, kAnswerWait));
    QCOMPARE(named(u"wage"_s).value_or(Word{}).kind, Words::Kind::Variable);
    const QList<Suggestion> suggestions = m_engine.vocabulary()->suggestionsFor(u"wa"_s, 2);
    QCOMPARE(suggestions.constFirst().name, u"wage"_s);
    QCOMPARE(suggestions.constFirst().group, u"Variables"_s);
}

void WordCheck::currencyAnswersCarryTheirRatesDate()
{
    const Answer conversion = committed(u"100 USD to EUR"_s);
    QCOMPARE(conversion.error, QString());
    QVERIFY(conversion.ratesDate.isValid());
    QVERIFY(conversion.ratesDate <= QDate::currentDate());
    QVERIFY(!committed(u"5 ft to cm"_s).ratesDate.isValid());
    QVERIFY(!live(u"6×7"_s).ratesDate.isValid());
}

std::unique_ptr<QObject> wordCheck(Engine &engine)
{
    return std::make_unique<WordCheck>(engine);
}

#include "wordcheck.moc"
