pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: group
    default property alias rows: column.data
    property bool roomy: false
    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight
    radius: Tokens.inner
    color: Theme.alpha(Theme.fg, Tokens.fill)

    Column {
        id: column
        width: group.width
    }
}
