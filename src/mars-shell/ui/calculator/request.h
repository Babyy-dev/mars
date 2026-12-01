#pragma once

#include <QString>

#include "engine.h"
#include "requestkind.h"

struct Request
{
    RequestKind kind = RequestKind::Live;
    QString text;
    quint64 serial = 0;
    Engine::Angle angle = Engine::Angle::Degrees;
    Engine::NumberFormat numberFormat = Engine::NumberFormat::Normal;
    int precision = 0;
    int decimals = 0;
};
