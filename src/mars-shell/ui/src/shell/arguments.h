#pragma once

#include <QString>
#include <optional>

#include "shell.h"

struct Arguments {
    Shell::Options shell;
    QString socket;
    QString app;
};

std::optional<Arguments> parseArguments(int argc, char **argv);
void printUsage();
