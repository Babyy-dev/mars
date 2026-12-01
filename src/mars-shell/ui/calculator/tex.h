#pragma once

#include <QChar>
#include <QString>
#include <string>

class MathStructure;

inline constexpr QChar kBlank = u'\u25A2';

struct Echo
{
    QString tex;
    bool worthShowing = false;
};

QString withBlanksQuoted(QString text);
Echo echoOf(const MathStructure &parsed, const std::string &conversion);
