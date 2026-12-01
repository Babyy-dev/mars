#include "windowcheck.h"

#include <QCoreApplication>
#include <QTest>

int main(int argc, char **argv)
{
    QCoreApplication application(argc, argv);
    const std::unique_ptr<QObject> checks[] = {
        keyTableCheck(),    arrangementCheck(), keypadCheck(),     editCheck(),
        shownAnswerCheck(), shortNumberCheck(), echoCheck(),       entryCheck(),
        matrixDraftCheck(), variableNamingCheck(), historyCheck(), completionCheck(),
        ratesNoteCheck()};
    int failures = 0;
    for (const auto &check : checks)
        failures += QTest::qExec(check.get(), argc, argv);
    return failures;
}
