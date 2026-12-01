pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: group
    default property alias rows: column.data
    property bool roomy: false
    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight
    Concentric.minimum: Tokens.control
    Concentric.radius: Concentric.largest
    radius: Concentric.largest
    color: Theme.alpha(Theme.fg, Tokens.fill)

    Column {
        id: column
        width: group.width
    }
}
