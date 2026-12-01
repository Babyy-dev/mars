#include <QTest>

#include "shell/calculatorupdate.h"

using namespace Qt::StringLiterals;

namespace {

const QString kFace = u"qrc:/qt/qml/Mars/qml/calculator/CalculatorFace.qml:3:1: "_s;
const QString kPlugin = u"/home/alice/.local/lib/mars/qml/Mars/Calculator/libmars-calculator.so"_s;
const QString kNoSuchFile = u": cannot open shared object file: No such file or directory"_s;
const QString kPluginFailed = u"plugin cannot be loaded for module \"Mars.Calculator\": "_s;

QString cannotLoad(const QString &reason)
{
    return kFace + kPluginFailed + u"Cannot load library "_s + kPlugin + u": "_s + reason;
}

QString missing(const QString &library)
{
    return cannotLoad(library + kNoSuchFile);
}

constexpr calculator_update::UpdateState kMarkerWritten{.markerWritten = true};
constexpr calculator_update::UpdateState kRebuildRunning{.rebuildRunning = true};
constexpr calculator_update::UpdateState kNoUpdate{};

}

class CalculatorUpdateCheck : public QObject
{
    Q_OBJECT
private Q_SLOTS:
    void theMissingLibraryIsTheOneTheLoaderCouldNotOpen()
    {
        QCOMPARE(calculator_update::missingLibrary(missing(u"libqalculate.so.23"_s)),
                 u"libqalculate.so.23"_s);
        const QString inBrackets = u"(libqalculate.so.24"_s + kNoSuchFile + u")"_s;
        QCOMPARE(calculator_update::missingLibrary(inBrackets), u"libqalculate.so.24"_s);
        QCOMPARE(calculator_update::missingLibrary(cannotLoad(u"undefined symbol: _ZN4Calc"_s)),
                 QString());
    }

    void aMissingEngineLibraryWaitsWhileAnUpdateIsUnderway()
    {
        const QString qalculate = missing(u"libqalculate.so.23"_s);
        const QString mathText = missing(u"libJKQTMathText6_RelWithDebInfo.so.5.0.0"_s);
        QVERIFY(calculator_update::waitsForRebuild(qalculate, kMarkerWritten));
        QVERIFY(calculator_update::waitsForRebuild(qalculate, kRebuildRunning));
        QVERIFY(calculator_update::waitsForRebuild(mathText, kMarkerWritten));
        QVERIFY(calculator_update::waitsForRebuild(mathText, kRebuildRunning));
    }

    void aMissingEngineLibraryWithNoUpdateUnderwayCouldNotStart()
    {
        QVERIFY(!calculator_update::waitsForRebuild(missing(u"libqalculate.so.23"_s), kNoUpdate));
        QVERIFY(!calculator_update::waitsForRebuild(
            missing(u"libJKQTMathText6_RelWithDebInfo.so.5.0.0"_s), kNoUpdate));
    }

    void everyOtherFailureCouldNotStartEvenDuringAnUpdate()
    {
        const QStringList others{
            missing(u"libQt6Qml.so.6"_s),
            missing(u"libqalculator-extra.so.1"_s),
            cannotLoad(u"undefined symbol: _ZN10Calculator9calculateERK"_s),
            kFace + u"module \"Mars.Calculator\" plugin \"mars-calculator\" not found"_s,
            kFace + u"Type CalculatorDisplay unavailable"_s,
            QString(),
        };
        for (const QString &failure : others) {
            QVERIFY2(!calculator_update::waitsForRebuild(failure, kMarkerWritten),
                     qPrintable(failure));
            QVERIFY2(!calculator_update::waitsForRebuild(failure, kRebuildRunning),
                     qPrintable(failure));
        }
    }
};

QTEST_APPLESS_MAIN(CalculatorUpdateCheck)

#include "calculatorupdatecheck.moc"
