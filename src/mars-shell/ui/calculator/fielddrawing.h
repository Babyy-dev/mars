#pragma once

#include <QString>

#include "edits.h"

inline TextField fieldDrawn(const QString &drawn)
{
    QString text = drawn;
    const qsizetype caret = text.indexOf(u'|');
    if (caret >= 0) {
        text.remove(caret, 1);
        return {.text = text, .selectionStart = int(caret), .selectionEnd = int(caret)};
    }
    const qsizetype start = text.indexOf(u'[');
    text.remove(start, 1);
    const qsizetype end = text.indexOf(u']');
    text.remove(end, 1);
    return {.text = text, .selectionStart = int(start), .selectionEnd = int(end)};
}

inline QString drawn(const TextField &field)
{
    QString text = field.text;
    if (field.selectionStart == field.selectionEnd)
        return text.insert(field.selectionStart, u'|');
    text.insert(field.selectionEnd, u']');
    return text.insert(field.selectionStart, u'[');
}
