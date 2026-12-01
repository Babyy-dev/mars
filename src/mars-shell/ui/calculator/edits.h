#pragma once

#include <QString>
#include <optional>

#include "textchange.h"

inline constexpr QChar kBlank = QChar(0x25A2);
inline constexpr QChar kMinus = QChar(0x2212);
inline const QString kAnswerName = QStringLiteral("Ans");

struct TextField
{
    QString text;
    int selectionStart = 0;
    int selectionEnd = 0;
};

TextChange insertion(const TextField &field, const QString &insert, bool afterEquals);
TextChange matrixFunctionApplied(const TextField &field, const QString &opening, bool afterEquals,
                                 bool answerIsMatrix);
std::optional<TextChange> backspaceDeletion(const TextField &field);
std::optional<TextChange> blankSelection(const TextField &field, bool forward);
TextChange signFlip(const TextField &field, bool afterEquals);
TextChange clearing(const TextField &field);
TextChange rewriting(const TextField &field, const QString &text);
TextChange caretMove(int position);
QString pastable(const QString &clipboard);
QString valueToStore(const TextField &field, bool afterEquals);
