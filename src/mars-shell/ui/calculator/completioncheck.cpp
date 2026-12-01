#include <QSignalSpy>
#include <QTest>

#include "browselist.h"
#include "completion.h"
#include "vocabulary.h"
#include "windowcheck.h"

using namespace Qt::StringLiterals;

namespace {

using Words::Kind;

const QList<Word> kWords = {
    {Kind::Unit, {u"ft"_s, u"foot"_s, u"feet"_s}, u"Foot"_s, u"Length"_s},
    {Kind::Unit, {u"pc"_s, u"parsec"_s}, u"Parsec"_s, u"Length"_s},
    {Kind::Unit, {u"rad"_s, u"radian"_s, u"radians"_s}, u"Radian"_s, u"Angle/Plane Angle"_s},
    {Kind::Unit, {u"rad_radioactivity"_s}, u"Rad"_s, u"Radioactivity/Absorbed Dose"_s},
    {Kind::Unit, {u"Pa"_s, u"pascal"_s}, u"Pascal"_s, u"Force/Pressure"_s},
    {Kind::Unit, {u"W"_s, u"watt"_s}, u"Watt"_s, u"Energy/Power"_s},
    {Kind::Function, {u"sin"_s}, u"Sine"_s, u"Trigonometry"_s},
    {Kind::Function, {u"sinh"_s}, u"Hyperbolic Sine"_s, u"Trigonometry"_s},
    {Kind::Function, {u"sign"_s}, u"Signum"_s, u"Special Functions"_s},
    {Kind::Function, {u"sec"_s}, u"Secant"_s, u"Trigonometry"_s},
    {Kind::Constant,
     {u"planck"_s, u"ℎ"_s},
     u"Planck Constant"_s,
     u"Physical Constants/Universal Constants"_s},
    {Kind::Constant, {u"pi"_s, u"π"_s}, u"Archimedes' Constant (pi)"_s, u"Basic Constants"_s},
    {Kind::Variable, {u"rate"_s}, u"rate"_s, {}},
    {Kind::Variable, {u"ftx"_s}, u"ftx"_s, {}},
};

QStringList namesOf(const QList<Suggestion> &suggestions)
{
    QStringList names;
    for (const Suggestion &suggestion : suggestions)
        names.append(suggestion.name);
    return names;
}

QStringList titlesOf(const BrowseList &list)
{
    QStringList titles;
    for (int row = 0; row < list.rowCount(); ++row)
        titles.append(list.index(row).data(BrowseList::TitleRole).toString());
    return titles;
}

}

class CompletionCheck : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void init();
    void shorterNamesFirst();
    void ownVariablesBeforeShorterNames();
    void exactNameFirst();
    void sameCaseFirst();
    void oneRowPerWord();
    void endsAtTheMost();
    void unknownPrefixSuggestsNothing();
    void namesTheGroup();
    void completesTheWordBeforeTheCaret();
    void digitsBeforeAWordStayPut();
    void needsTwoLettersAtTheEndOfAWord();
    void leavesOutWhatIsAlreadyTyped();
    void quietWhileInactive();
    void arrowsChooseAndTabAccepts();
    void escapeHidesUntilTheTextChanges();
    void acceptedWordIsNotSuggestedAgain();
    void keysPassThroughWithNothingShown();
    void followsANewVocabulary();
    void browsesOneKindByGroupThenTitle();
    void browseFilterMatchesNamesAndTitles();

private:
    void type(const QString &text);

    Vocabulary m_vocabulary;
    Completion m_completion;
};

void CompletionCheck::init()
{
    m_vocabulary.replace(kWords);
    m_completion.setActive(true);
    m_completion.setVocabulary(&m_vocabulary);
    type({});
}

void CompletionCheck::type(const QString &text)
{
    m_completion.setText(text);
    m_completion.setCaret(int(text.size()));
}

void CompletionCheck::shorterNamesFirst()
{
    const QList<Suggestion> suggestions = m_vocabulary.suggestionsFor(u"si"_s, 10);
    QCOMPARE(namesOf(suggestions), (QStringList{u"sin"_s, u"sign"_s, u"sinh"_s}));
    QCOMPARE(suggestions.at(0).insertion, u"sin("_s);
}

void CompletionCheck::ownVariablesBeforeShorterNames()
{
    QCOMPARE(namesOf(m_vocabulary.suggestionsFor(u"ra"_s, 10)),
             (QStringList{u"rate"_s, u"rad"_s, u"rad_radioactivity"_s}));
}

void CompletionCheck::exactNameFirst()
{
    QCOMPARE(namesOf(m_vocabulary.suggestionsFor(u"ft"_s, 10)), (QStringList{u"ft"_s, u"ftx"_s}));
}

void CompletionCheck::sameCaseFirst()
{
    QCOMPARE(namesOf(m_vocabulary.suggestionsFor(u"pa"_s, 10)),
             (QStringList{u"parsec"_s, u"pascal"_s}));
    QCOMPARE(namesOf(m_vocabulary.suggestionsFor(u"Pa"_s, 10)),
             (QStringList{u"Pa"_s, u"parsec"_s}));
}

void CompletionCheck::oneRowPerWord()
{
    const QList<Suggestion> suggestions = m_vocabulary.suggestionsFor(u"f"_s, 10);
    QCOMPARE(namesOf(suggestions), (QStringList{u"ftx"_s, u"ft"_s}));
    QCOMPARE(suggestions.at(1).title, u"Foot"_s);
}

void CompletionCheck::endsAtTheMost()
{
    QCOMPARE(namesOf(m_vocabulary.suggestionsFor(u"s"_s, 2)), (QStringList{u"sec"_s, u"sin"_s}));
}

void CompletionCheck::unknownPrefixSuggestsNothing()
{
    QVERIFY(m_vocabulary.suggestionsFor(u"zz"_s, 10).isEmpty());
    QVERIFY(m_vocabulary.suggestionsFor(u"A"_s, 10).isEmpty());
    QVERIFY(m_vocabulary.suggestionsFor(u"sinhh"_s, 10).isEmpty());
}

void CompletionCheck::namesTheGroup()
{
    QCOMPARE(m_vocabulary.suggestionsFor(u"planck"_s, 1).at(0).group, u"Universal Constants"_s);
    QCOMPARE(m_vocabulary.suggestionsFor(u"rate"_s, 1).at(0).group, u"Variables"_s);
}

void CompletionCheck::completesTheWordBeforeTheCaret()
{
    QSignalSpy changes(&m_completion, &Completion::changeAsked);
    type(u"2×si"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), (QStringList{u"sin"_s, u"sign"_s, u"sinh"_s}));
    m_completion.accept(0);
    QCOMPARE(changes.size(), 1);
    const auto change = changes.at(0).at(0).value<TextChange>();
    const TextChange expected{
        .from = 2, .to = 4, .text = u"sin("_s, .selectionStart = 6, .selectionEnd = 6};
    QCOMPARE(change, expected);
    m_completion.setText(u"si+2"_s);
    m_completion.setCaret(2);
    QCOMPARE(m_completion.suggestions().size(), 3);
}

void CompletionCheck::digitsBeforeAWordStayPut()
{
    QSignalSpy changes(&m_completion, &Completion::changeAsked);
    type(u"5fe"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), QStringList{u"feet"_s});
    m_completion.accept(0);
    const auto change = changes.at(0).at(0).value<TextChange>();
    QCOMPARE(change.from, 1);
    QCOMPARE(change.text, u"feet"_s);
}

void CompletionCheck::needsTwoLettersAtTheEndOfAWord()
{
    type(u"2×s"_s);
    QVERIFY(m_completion.suggestions().isEmpty());
    type(u"12"_s);
    QVERIFY(m_completion.suggestions().isEmpty());
    m_completion.setText(u"planck"_s);
    m_completion.setCaret(3);
    QVERIFY(m_completion.suggestions().isEmpty());
}

void CompletionCheck::leavesOutWhatIsAlreadyTyped()
{
    type(u"planck"_s);
    QVERIFY(m_completion.suggestions().isEmpty());
    type(u"ft"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), QStringList{u"ftx"_s});
    type(u"sin"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), (QStringList{u"sin"_s, u"sinh"_s}));
}

void CompletionCheck::quietWhileInactive()
{
    m_completion.setActive(false);
    type(u"si"_s);
    QVERIFY(m_completion.suggestions().isEmpty());
    m_completion.setActive(true);
    QCOMPARE(m_completion.suggestions().size(), 3);
}

void CompletionCheck::arrowsChooseAndTabAccepts()
{
    QSignalSpy changes(&m_completion, &Completion::changeAsked);
    type(u"si"_s);
    QVERIFY(m_completion.steer(Qt::Key_Down));
    QCOMPARE(m_completion.chosen(), 1);
    QVERIFY(m_completion.steer(Qt::Key_Up));
    QVERIFY(m_completion.steer(Qt::Key_Up));
    QCOMPARE(m_completion.chosen(), 2);
    QVERIFY(m_completion.steer(Qt::Key_Tab));
    QCOMPARE(changes.size(), 1);
    QCOMPARE(changes.at(0).at(0).value<TextChange>().text, u"sinh("_s);
    type(u"sig"_s);
    QCOMPARE(m_completion.chosen(), 0);
}

void CompletionCheck::escapeHidesUntilTheTextChanges()
{
    type(u"si"_s);
    QVERIFY(m_completion.steer(Qt::Key_Escape));
    QVERIFY(m_completion.suggestions().isEmpty());
    type(u"sin"_s);
    QCOMPARE(m_completion.suggestions().size(), 2);
}

void CompletionCheck::acceptedWordIsNotSuggestedAgain()
{
    QSignalSpy changes(&m_completion, &Completion::changeAsked);
    type(u"2×ra"_s);
    QCOMPARE(m_completion.suggestions().at(1).name, u"rad"_s);
    m_completion.accept(1);
    const auto change = changes.at(0).at(0).value<TextChange>();
    const QString applied = u"2×ra"_s.replace(change.from, change.to - change.from, change.text);
    QCOMPARE(applied, u"2×rad"_s);
    m_completion.setText(applied);
    m_completion.setCaret(change.selectionEnd);
    QVERIFY(m_completion.suggestions().isEmpty());
    type(u"2×rad_"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), QStringList{u"rad_radioactivity"_s});
}

void CompletionCheck::keysPassThroughWithNothingShown()
{
    type(u"12+3"_s);
    QVERIFY(!m_completion.steer(Qt::Key_Tab));
    QVERIFY(!m_completion.steer(Qt::Key_Escape));
    QVERIFY(!m_completion.steer(Qt::Key_Down));
    type(u"si"_s);
    QVERIFY(!m_completion.steer(Qt::Key_Return));
    QVERIFY(!m_completion.steer(Qt::Key_Left));
}

void CompletionCheck::followsANewVocabulary()
{
    type(u"wa"_s);
    QCOMPARE(namesOf(m_completion.suggestions()), QStringList{u"watt"_s});
    QList<Word> words = kWords;
    words.append({Kind::Variable, {u"wage"_s}, u"wage"_s, {}});
    m_vocabulary.replace(words);
    QCOMPARE(namesOf(m_completion.suggestions()), (QStringList{u"wage"_s, u"watt"_s}));
}

void CompletionCheck::browsesOneKindByGroupThenTitle()
{
    BrowseList list;
    list.setVocabulary(&m_vocabulary);
    list.setKind(Kind::Unit);
    QCOMPARE(titlesOf(list), (QStringList{u"Radian"_s, u"Watt"_s, u"Pascal"_s, u"Foot"_s,
                                          u"Parsec"_s, u"Rad"_s}));
    const QList<bool> startsGroup = {true, true, true, true, false, true};
    for (int row = 0; row < list.rowCount(); ++row)
        QCOMPARE(list.index(row).data(BrowseList::StartsGroupRole).toBool(), startsGroup.at(row));
    QCOMPARE(list.index(0).data(BrowseList::GroupRole).toString(), u"Plane Angle"_s);
    QCOMPARE(list.index(3).data(BrowseList::NamesRole).toString(), u"ft · foot · feet"_s);
    QCOMPARE(list.index(3).data(BrowseList::InsertionRole).toString(), u"ft"_s);
    list.setKind(Kind::Function);
    QCOMPARE(titlesOf(list), (QStringList{u"Signum"_s, u"Hyperbolic Sine"_s, u"Secant"_s,
                                          u"Sine"_s}));
    QCOMPARE(list.index(3).data(BrowseList::InsertionRole).toString(), u"sin("_s);
}

void CompletionCheck::browseFilterMatchesNamesAndTitles()
{
    BrowseList list;
    list.setVocabulary(&m_vocabulary);
    list.setKind(Kind::Unit);
    list.setFilter(u"FEET"_s);
    QCOMPARE(titlesOf(list), QStringList{u"Foot"_s});
    QVERIFY(list.index(0).data(BrowseList::StartsGroupRole).toBool());
    list.setKind(Kind::Function);
    list.setFilter(u"sine"_s);
    QCOMPARE(titlesOf(list), (QStringList{u"Hyperbolic Sine"_s, u"Sine"_s}));
    list.setFilter(u"  "_s);
    QCOMPARE(list.rowCount(), 4);
}

std::unique_ptr<QObject> completionCheck()
{
    return std::make_unique<CompletionCheck>();
}

#include "completioncheck.moc"
