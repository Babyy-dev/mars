pragma ComponentBehavior: Bound
import QtQuick

Txt {
    x: 10
    width: (parent ? parent.width : 200) - 20
    topPadding: 6
    wrapMode: Text.Wrap
    font.pixelSize: Tokens.secondary
    color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
}
