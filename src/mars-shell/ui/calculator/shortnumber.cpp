#include "shortnumber.h"

#include <QStringView>
#include <cstdlib>
#include <optional>

using namespace Qt::StringLiterals;

namespace {

constexpr qsizetype kGroupSize = 3;
constexpr int kLargestSuperscriptPower = 9;
constexpr QChar kMinus = u'\u2212';
constexpr QChar kSuperscriptMinus = u'\u207B';
constexpr QChar kGroupSeparator = u'\u202F';
constexpr QStringView kSuperscriptDigits = u"⁰¹²³⁴⁵⁶⁷⁸⁹";
constexpr QStringView kTimesTen = u"× 10";
constexpr QStringView kTen = u"10";

struct Decimal
{
    bool negative = false;
    QString digits;
    int exponent = 0;
};

bool isMinus(QChar sign)
{
    return sign == u'-' || sign == kMinus;
}

bool isDigit(QChar character)
{
    return character >= u'0' && character <= u'9';
}

std::optional<int> powerOf(QStringView written)
{
    bool negative = false;
    QString digits;
    if (written.startsWith(u'^')) {
        written = written.sliced(1);
        negative = !written.isEmpty() && isMinus(written.front());
        for (const QChar character : written.sliced(negative ? 1 : 0)) {
            if (!isDigit(character))
                return std::nullopt;
            digits += character;
        }
    } else {
        negative = written.startsWith(kSuperscriptMinus);
        for (const QChar character : written.sliced(negative ? 1 : 0)) {
            const qsizetype digit = kSuperscriptDigits.indexOf(character);
            if (digit < 0)
                return std::nullopt;
            digits += QChar(char16_t(u'0' + digit));
        }
    }
    bool isNumber = false;
    const int power = digits.toInt(&isNumber);
    if (!isNumber)
        return std::nullopt;
    return negative ? -power : power;
}

struct Mantissa
{
    QString digits;
    qsizetype wholeDigits = 0;
    qsizetype length = 0;
};

Mantissa mantissaOf(QStringView text)
{
    Mantissa mantissa{.digits = {}, .wholeDigits = -1};
    for (; mantissa.length < text.size(); ++mantissa.length) {
        const qsizetype at = mantissa.length;
        const QChar character = text[at];
        const bool groupSpace =
            character.isSpace() && at + 1 < text.size() && isDigit(text[at + 1]);
        if (isDigit(character))
            mantissa.digits += character;
        else if (character == u'.' && mantissa.wholeDigits < 0 && !mantissa.digits.isEmpty())
            mantissa.wholeDigits = mantissa.digits.size();
        else if (!groupSpace)
            break;
    }
    if (mantissa.wholeDigits < 0)
        mantissa.wholeDigits = mantissa.digits.size();
    return mantissa;
}

Decimal normalized(bool negative, const Mantissa &mantissa, int power)
{
    qsizetype first = 0;
    while (first < mantissa.digits.size() && mantissa.digits[first] == u'0')
        ++first;
    if (first == mantissa.digits.size())
        return {.digits = u"0"_s};
    QString digits = mantissa.digits.sliced(first);
    while (digits.size() > 1 && digits.back() == u'0')
        digits.chop(1);
    return {.negative = negative,
            .digits = digits,
            .exponent = int(mantissa.wholeDigits - first - 1) + power};
}

std::optional<Decimal> decimalOf(const QString &number)
{
    QStringView rest = QStringView(number).trimmed();
    const bool negative = !rest.isEmpty() && isMinus(rest.front());
    rest = rest.sliced(negative ? 1 : 0);
    Mantissa mantissa = mantissaOf(rest);
    if (mantissa.digits.isEmpty())
        return std::nullopt;
    const QStringView tail = rest.sliced(mantissa.length).trimmed();
    if (tail.isEmpty())
        return normalized(negative, mantissa, 0);
    const bool bareTen = mantissa.digits == kTen && mantissa.wholeDigits == kTen.size();
    if (!tail.startsWith(kTimesTen) && !bareTen)
        return std::nullopt;
    const std::optional<int> power = powerOf(bareTen ? tail : tail.sliced(kTimesTen.size()));
    if (!power)
        return std::nullopt;
    if (bareTen)
        mantissa = {.digits = u"1"_s, .wholeDigits = 1, .length = 0};
    return normalized(negative, mantissa, *power);
}

Decimal roundedTo(Decimal decimal, qsizetype significant)
{
    if (decimal.digits.size() <= significant)
        return decimal;
    const bool roundsUp = decimal.digits[significant] >= u'5';
    decimal.digits.truncate(significant);
    if (roundsUp) {
        qsizetype at = significant - 1;
        while (at >= 0 && decimal.digits[at] == u'9') {
            decimal.digits[at] = u'0';
            --at;
        }
        if (at < 0) {
            decimal.digits.prepend(u'1');
            ++decimal.exponent;
        } else {
            decimal.digits[at] = QChar(decimal.digits[at].unicode() + 1);
        }
    }
    while (decimal.digits.size() > 1 && decimal.digits.back() == u'0')
        decimal.digits.chop(1);
    return decimal;
}

QString groupedFraction(QStringView digits)
{
    QString grouped;
    for (qsizetype at = 0; at < digits.size(); ++at) {
        if (at > 0 && at % kGroupSize == 0)
            grouped += kGroupSeparator;
        grouped += digits[at];
    }
    return grouped;
}

QString powerWritten(int exponent)
{
    if (exponent > 0 && exponent <= kLargestSuperscriptPower)
        return kSuperscriptDigits[exponent];
    const QString sign = exponent < 0 ? QString(kMinus) : QString();
    return u'^' + sign + QString::number(std::abs(exponent));
}

QString written(const Decimal &decimal)
{
    const QString sign = decimal.negative ? QString(kMinus) : QString();
    if (decimal.digits == u"1" && decimal.exponent != 0)
        return sign + kTen + powerWritten(decimal.exponent);
    QString text = sign + decimal.digits.front();
    if (decimal.digits.size() > 1)
        text += u'.' + groupedFraction(QStringView(decimal.digits).sliced(1));
    if (decimal.exponent != 0)
        text += u" "_s + kTimesTen + powerWritten(decimal.exponent);
    return text;
}

}

QString scientificWithin(const QString &number, int roomInDigits)
{
    const std::optional<Decimal> decimal = decimalOf(number);
    if (!decimal)
        return {};
    for (qsizetype significant = decimal->digits.size(); significant > 1; --significant) {
        const QString shortened = written(roundedTo(*decimal, significant));
        if (shortened.size() <= roomInDigits)
            return shortened;
    }
    return written(roundedTo(*decimal, 1));
}

void ShortNumber::setNumber(const QString &number)
{
    if (number == m_number)
        return;
    m_number = number;
    Q_EMIT numberChanged();
    rewrite();
}

void ShortNumber::setRoomInDigits(int roomInDigits)
{
    if (roomInDigits == m_roomInDigits)
        return;
    m_roomInDigits = roomInDigits;
    Q_EMIT roomInDigitsChanged();
    rewrite();
}

void ShortNumber::rewrite()
{
    const QString scientific = scientificWithin(m_number, m_roomInDigits);
    if (scientific == m_scientific)
        return;
    m_scientific = scientific;
    Q_EMIT scientificChanged();
}
