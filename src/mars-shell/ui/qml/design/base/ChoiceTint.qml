pragma ComponentBehavior: Bound
import QtQuick

Tint {
    property bool chosen: false
    property bool hovered: false
    property bool cursor: false

    Concentric.minimum: Tokens.control
    radius: Concentric.largest
    level: hovered ? Tokens.hover : 0
    firm: chosen ? Tokens.selected : cursor ? Tokens.hover : 0
}
