pragma ComponentBehavior: Bound
import QtQuick

Item {
    required property bool current
    opacity: current ? 1 : 0
    visible: opacity > 0
    enabled: current
    Behavior on opacity { NumberAnimation { duration: Tokens.slideMs; easing.type: Easing.OutCubic } }
}
