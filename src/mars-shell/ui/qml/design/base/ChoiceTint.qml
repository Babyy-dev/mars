pragma ComponentBehavior: Bound
import QtQuick

Tint {
    property bool chosen: false
    property bool hovered: false
    property bool cursor: false

    radius: Tokens.inner
    level: hovered ? Tokens.hover : 0
    firm: chosen ? Tokens.selected : cursor ? Tokens.hover : 0
}
