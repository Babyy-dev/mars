#pragma once

#include <QDate>
#include <QList>

#include "ratesfile.h"

class Calculator;

QDate ratesDate(Calculator &calculator, int sourcesUsed);
bool ratesStale(Calculator &calculator, int sourcesUsed);
QList<RatesFile> ratesFiles(Calculator &calculator, int sourcesUsed);
