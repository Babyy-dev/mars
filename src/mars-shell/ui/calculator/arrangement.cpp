#include "arrangement.h"

namespace {

constexpr qreal kFullBoardLeastWidth = 880;
constexpr qreal kFullBoardLeastHeight = 540;
constexpr qreal kSideBySideLeastWidth = 600;
constexpr qreal kSideBySideLeastAspect = 1.02;

}

Keypad::Arrangement arrangementFor(QSizeF window)
{
    if (window.width() >= kFullBoardLeastWidth && window.height() >= kFullBoardLeastHeight)
        return Keypad::FullBoard;
    if (window.width() >= kSideBySideLeastWidth
        && window.width() > kSideBySideLeastAspect * window.height())
        return Keypad::SideBySide;
    return Keypad::Stacked;
}
