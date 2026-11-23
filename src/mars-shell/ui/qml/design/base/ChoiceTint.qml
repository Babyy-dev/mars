pragma ComponentBehavior: Bound
import QtQuick

Tint {
    property bool chosen: false
    property bool hovered: false
    property bool cursor: false

    radius: Tokens.inner
    level: chosen ? Tokens.selected : hovered || cursor ? Tokens.hover : 0
}
