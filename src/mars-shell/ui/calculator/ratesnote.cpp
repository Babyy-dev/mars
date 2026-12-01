#include "ratesnote.h"

#include <QLocale>

using namespace Qt::StringLiterals;

QString ratesNote(const QDate &rates, const QDate &today)
{
    if (!rates.isValid())
        return {};
    if (rates == today)
        return u"Rates from today"_s;
    const QString format = rates.year() == today.year() ? u"d MMM"_s : u"d MMM yyyy"_s;
    return u"Rates from "_s + QLocale().toString(rates, format);
}
