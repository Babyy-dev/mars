pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: tile
    property var rows: []
    property int times: 1
    property bool paper: false
    property int target: 160
    signal clicked()
    width: code.width + 2 * Tokens.qrPad * times
    height: width
    radius: Tokens.inner * times
    color: paper ? "white" : Theme.fg
    QrCode { id: code; x: Tokens.qrPad * tile.times; y: x; rows: tile.rows; times: tile.times; target: tile.target; color: tile.paper ? "black" : Theme.bg }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: tile.clicked() }
}
