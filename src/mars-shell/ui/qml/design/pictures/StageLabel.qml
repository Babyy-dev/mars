pragma ComponentBehavior: Bound
import QtQuick

Txt {
    property bool quiet: false
    readonly property real inkAlpha: 0.95
    readonly property real quietAlpha: 0.72
    color: Qt.rgba(1, 1, 1, quiet ? quietAlpha : inkAlpha)
    elide: Text.ElideRight
}
