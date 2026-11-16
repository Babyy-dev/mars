pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: header
    property string text
    property bool first: false
    property bool busy: false
    property int above: 14
    property Component trail: null
    readonly property bool boxed: busy || trail !== null
    width: parent ? parent.width : implicitWidth
    implicitHeight: (first ? 0 : above) + Math.max(boxed ? 24 : 0, label.implicitHeight) + 6
    Txt {
        id: label
        x: 10
        y: header.first ? 0 : header.above
        height: Math.max(header.boxed ? 24 : 0, implicitHeight)
        text: header.text
        font.pixelSize: Tokens.secondary
        font.weight: Font.DemiBold
        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }
    Loader {
        sourceComponent: header.trail
        active: header.trail !== null
        anchors.right: parent.right
        anchors.rightMargin: 10
        y: label.y + (label.height - height) / 2
    }
    Spinner {
        visible: header.busy
        spinning: header.busy
        anchors.right: parent.right
        anchors.rightMargin: 10 + 5
        y: label.y + (label.height - height) / 2
    }
}
