#pragma once

#include <chrono>
#include <optional>

class MeasurementSwitches
{
public:
    enum class Pacing { Fresh, Qt, All, Late };
    enum class Timing { Off, FirstFrames, EveryFrame };

    static const MeasurementSwitches &get();

    Pacing pacing = Pacing::Fresh;
    bool pacingStepsBack = true;
    std::chrono::milliseconds lateSyncMargin{4};
    Timing timing = Timing::Off;
    bool trace = false;
    std::optional<int> swapInterval;

private:
    MeasurementSwitches();
};
