#include "calculatorupdate.h"

#include <QRegularExpression>
#include <QStringView>
#include <algorithm>
#include <array>

using namespace Qt::StringLiterals;

namespace calculator_update {

namespace {

constexpr std::array<QStringView, 2> kRebuiltForLibraries{u"libqalculate.so.", u"libJKQT"};

}

QString missingLibrary(const QString &loadError)
{
    static const QRegularExpression missing(
        uR"((lib[^\s:/()]+\.so[^\s:()]*): cannot open shared object file)"_s);
    return missing.match(loadError).captured(1);
}

bool waitsForRebuild(const QString &loadError, UpdateState update)
{
    if (!update.markerWritten && !update.rebuildRunning)
        return false;
    const QString library = missingLibrary(loadError);
    return std::ranges::any_of(kRebuiltForLibraries, [&library](QStringView prefix) {
        return library.startsWith(prefix);
    });
}

}
