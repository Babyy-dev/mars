#pragma once

#include <QString>

namespace calculator_update {

struct UpdateState {
    bool markerWritten = false;
    bool rebuildRunning = false;
};

QString missingLibrary(const QString &loadError);

bool waitsForRebuild(const QString &loadError, UpdateState update);

}
