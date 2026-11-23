pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: tile
    property var rows: []
    property int times: 1
    property bool paper: false
    property int target: 160
    property int fits: 0
    property string over
    property string overGlyph
    readonly property int quiet: Math.max(Tokens.qrPad * times, Tokens.qrQuietModules * code.cell)
    readonly property bool covered: over !== ""
    readonly property real coveredAlpha: 0.18
    signal clicked()
    width: code.width + 2 * quiet
    height: width
    radius: Tokens.inner * times
    color: paper ? "white" : Theme.fg
    QrCode {
        id: code
        x: tile.quiet
        y: x
        rows: tile.rows
        times: tile.times
        target: tile.fits > 0 && n > 0 ? Math.floor(tile.fits / (n + 2 * Tokens.qrQuietModules)) * n : tile.target
        color: tile.paper ? "black" : Theme.bg
        opacity: tile.covered ? tile.coveredAlpha : 1
        Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }
    }
    Column {
        anchors.centerIn: parent
        visible: tile.covered
        spacing: Tokens.subLeadGap
        Glyph {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: tile.overGlyph !== ""
            text: tile.overGlyph
            font.pixelSize: Tokens.display
            color: code.color
        }
        Txt {
            anchors.horizontalCenter: parent.horizontalCenter
            role: "strong"
            color: code.color
            text: tile.over
        }
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: tile.clicked() }
}
