#include <QSignalSpy>
#include <QTest>

#include "edits.h"
#include "entry.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

const QString kFraction = u"1/3+2"_s;
const QString kFractionTex = u"\\frac{1}{3}+2"_s;
const QString kIntegral = u"integrate(▢; ▢; ▢)"_s;
const QString kIntegralTex = u"\\int_{\\square }^{\\square } \\square \\,\\mathrm{d}x"_s;

}

class EchoCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void init();
    void cleanup();
    void drawsWhatTheEngineReadForTheLineOnScreen();
    void staleAnswerDrawsNothing();
    void blanksAreDrawnWithoutAResult();
    void landedAnswerKeepsItsEchoThroughAnsRefreshes();
    void editingAfterLandingFollowsTheNewLine();
    void refusedCommitKeepsTheLiveEcho();
    void plainLineHasNoEcho();

private:
    void commit(const Answer &answer);

    std::unique_ptr<Entry> m_entry;
};

void EchoCheck::init()
{
    m_entry = std::make_unique<Entry>();
}

void EchoCheck::cleanup()
{
    m_entry.reset();
}

void EchoCheck::commit(const Answer &answer)
{
    m_entry->typed(Qt::Key_Return, u"\r"_s);
    m_entry->answered(answer);
}

void EchoCheck::drawsWhatTheEngineReadForTheLineOnScreen()
{
    QSignalSpy echoes(m_entry.get(), &Entry::echoChanged);
    m_entry->setText(kFraction);
    m_entry->setLive({.expression = kFraction, .result = u"7/3"_s, .tex = kFractionTex});
    QCOMPARE(m_entry->echo(), kFractionTex);
    QCOMPARE(echoes.size(), 1);
}

void EchoCheck::staleAnswerDrawsNothing()
{
    m_entry->setText(kFraction);
    m_entry->setLive({.expression = kFraction, .tex = kFractionTex});
    m_entry->setText(kFraction + u"×"_s);
    QCOMPARE(m_entry->echo(), QString());
}

void EchoCheck::blanksAreDrawnWithoutAResult()
{
    m_entry->setText(kIntegral);
    m_entry->setLive({.expression = kIntegral, .tex = kIntegralTex});
    QCOMPARE(m_entry->echo(), kIntegralTex);
    QCOMPARE(m_entry->lead(), QString());
}

void EchoCheck::landedAnswerKeepsItsEchoThroughAnsRefreshes()
{
    m_entry->setText(kFraction);
    m_entry->setLive({.expression = kFraction, .tex = kFractionTex});
    commit({.expression = kFraction, .result = u"7/3"_s, .tex = kFractionTex});
    QVERIFY(m_entry->committed());
    m_entry->setLive({.expression = kAnswerName, .result = u"2.333"_s});
    QCOMPARE(m_entry->echo(), kFractionTex);
}

void EchoCheck::editingAfterLandingFollowsTheNewLine()
{
    m_entry->setText(kFraction);
    commit({.expression = kFraction, .result = u"7/3"_s, .tex = kFractionTex});
    m_entry->setText(u"2^10"_s);
    QCOMPARE(m_entry->echo(), QString());
    m_entry->setLive({.expression = u"2^10"_s, .result = u"1024"_s, .tex = u"2^{10}"_s});
    QCOMPARE(m_entry->echo(), u"2^{10}"_s);
}

void EchoCheck::refusedCommitKeepsTheLiveEcho()
{
    m_entry->setText(kIntegral);
    m_entry->setLive({.expression = kIntegral, .tex = kIntegralTex});
    commit({.expression = kIntegral,
            .error = u"empty blank"_s,
            .errorPosition = int(kIntegral.indexOf(kBlank)),
            .tex = kIntegralTex});
    QVERIFY(!m_entry->committed());
    QCOMPARE(m_entry->echo(), kIntegralTex);
}

void EchoCheck::plainLineHasNoEcho()
{
    m_entry->setText(u"12×7+3"_s);
    m_entry->setLive({.expression = u"12×7+3"_s, .result = u"87"_s});
    QCOMPARE(m_entry->echo(), QString());
    commit({.expression = u"12×7+3"_s, .result = u"87"_s});
    QCOMPARE(m_entry->echo(), QString());
}

std::unique_ptr<QObject> echoCheck()
{
    return std::make_unique<EchoCheck>();
}

#include "echocheck.moc"
