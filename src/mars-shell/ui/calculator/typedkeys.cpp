#include "typedkeys.h"

#include <QHash>

using namespace Qt::StringLiterals;

QString keyNameTyped(int key, const QString &text)
{
    switch (key) {
    case Qt::Key_Return:
    case Qt::Key_Enter:
        return u"eq"_s;
    case Qt::Key_Escape:
        return u"ac"_s;
    case Qt::Key_Backspace:
        return u"back"_s;
    default:
        break;
    }
    static const QHash<QString, QString> keyNames = {
        {u"0"_s, u"d0"_s}, {u"1"_s, u"d1"_s}, {u"2"_s, u"d2"_s},  {u"3"_s, u"d3"_s},
        {u"4"_s, u"d4"_s}, {u"5"_s, u"d5"_s}, {u"6"_s, u"d6"_s},  {u"7"_s, u"d7"_s},
        {u"8"_s, u"d8"_s}, {u"9"_s, u"d9"_s}, {u"."_s, u"dot"_s}, {u"+"_s, u"add"_s},
        {u"-"_s, u"sub"_s}, {u"*"_s, u"mul"_s}, {u"/"_s, u"div"_s}, {u"="_s, u"eq"_s},
        {u"("_s, u"lp"_s}, {u")"_s, u"rp"_s}, {u"^"_s, u"pow"_s}, {u"!"_s, u"fact"_s},
        {u"%"_s, u"pct"_s}};
    return keyNames.value(text);
}
