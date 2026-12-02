pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: outputPixels

    required property string output
    readonly property Topic monitors: Topic { name: outputPixels.output !== "" ? "hypr.monitors" : "" }
    readonly property var row: monitors.list.find(monitor => monitor.id === outputPixels.output) ?? null
    readonly property bool sideways: row !== null && row.transform % 2 === 1
    readonly property size size: row === null ? Qt.size(0, 0)
        : sideways ? Qt.size(row.height, row.width) : Qt.size(row.width, row.height)
    readonly property bool known: size.width > 0
}
