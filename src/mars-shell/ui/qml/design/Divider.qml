pragma ComponentBehavior: Bound
import QtQuick

Item {
    property bool section: false
    property int above: section ? 14 : 8
    property int below: section ? 12 : 8
    width: parent ? parent.width : 0
    implicitHeight: above + below + 1
    Rectangle {
        y: parent.above
        width: parent.width
        height: 1
        color: Theme.alpha(Theme.fg, Tokens.divider)
    }
}
