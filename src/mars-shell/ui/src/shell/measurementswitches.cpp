#include "measurementswitches.h"

#include <QByteArray>
#include <QtGlobal>

namespace {

MeasurementSwitches::Pacing pacingFromEnvironment()
{
    using Pacing = MeasurementSwitches::Pacing;
    if (qgetenv("QSG_RENDER_LOOP") != "threaded")
        return Pacing::Qt;
    const QByteArray chosen = qgetenv("MARS_UI_PACING");
    if (chosen == "qt")
        return Pacing::Qt;
    if (chosen == "all")
        return Pacing::All;
    if (chosen == "late")
        return Pacing::Late;
    return Pacing::Fresh;
}

MeasurementSwitches::Timing timingFromEnvironment(bool trace)
{
    using Timing = MeasurementSwitches::Timing;
    const int level = qEnvironmentVariableIntValue("MARS_UI_TIMING");
    if (level >= 2)
        return Timing::EveryFrame;
    if (level >= 1 || trace)
        return Timing::FirstFrames;
    return Timing::Off;
}

}

const MeasurementSwitches &MeasurementSwitches::get()
{
    static const MeasurementSwitches switches;
    return switches;
}

MeasurementSwitches::MeasurementSwitches()
    : pacing(pacingFromEnvironment())
    , trace(qEnvironmentVariableIntValue("MARS_UI_TRACE") == 1)
{
    if (qEnvironmentVariableIsSet("MARS_UI_PACE_SOLO"))
        pacingStepsBack = qEnvironmentVariableIntValue("MARS_UI_PACE_SOLO") != 0;
    if (qEnvironmentVariableIsSet("MARS_UI_PACE_MARGIN_MS"))
        lateSyncMargin = std::chrono::milliseconds(
            qEnvironmentVariableIntValue("MARS_UI_PACE_MARGIN_MS"));
    timing = timingFromEnvironment(trace);
    if (qEnvironmentVariableIsSet("MARS_UI_SWAP_INTERVAL"))
        swapInterval = qEnvironmentVariableIntValue("MARS_UI_SWAP_INTERVAL");
}
