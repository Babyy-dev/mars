pragma ComponentBehavior: Bound
import QtQuick

ScrollBox {
    required property bool current
    required property real below
    required property real windowWidth
    required property real windowHeight
    x: Tokens.appSide
    y: below + Tokens.appPageTop
    width: windowWidth - 2 * Tokens.appSide
    height: windowHeight - y - Tokens.appPageBottom
    maxHeight: height
    opacity: current ? 1 : 0
    visible: opacity > 0
    enabled: current
    Behavior on opacity { NumberAnimation { duration: Tokens.slideMs; easing.type: Easing.OutCubic } }
}
