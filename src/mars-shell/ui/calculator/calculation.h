#pragma once

#include <QString>
#include <libqalculate/qalculate.h>
#include <optional>

struct Request;

struct Failure
{
    QString error;
    int position = -1;
};

struct Calculation
{
    MathStructure value;
    PrintOptions printing;
    QString tex;
    std::optional<Failure> failure;
};

Calculation calculation(Calculator &calculator, const Request &request);
