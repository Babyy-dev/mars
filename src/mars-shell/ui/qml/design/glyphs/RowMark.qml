pragma ComponentBehavior: Bound
import QtQuick

Glyph {
    property bool outward: false
    leftPadding: outward ? Tokens.chevronGap : Tokens.markGap
    width: outward ? Tokens.chevronWidth + Tokens.chevronGap : implicitWidth
    horizontalAlignment: Text.AlignHCenter
    font.pixelSize: Tokens.secondary
    color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
}
