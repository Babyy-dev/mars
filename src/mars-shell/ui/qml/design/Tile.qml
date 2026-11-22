pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: tile

    property string glyph
    property string text
    property bool chosen: false
    property int padTop: 10
    property int padBottom: 8
    property bool sinks: false
    property int glyphSize: Tokens.glyph
    property string tip
    property string blocked
    readonly property bool usable: blocked === ""
    readonly property string shownTip: usable ? tip : blocked
    signal clicked()

    pressed: sinks && usable && tap.pressed
    opacity: usable ? 1 : Tokens.disabledAlpha
    layer.enabled: !usable
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            if (tile.usable)
                tile.clicked()
        }
    }
    onActiveFocusChanged: if (!usable) activeFocus ? Tip.hover(tile, blocked) : Tip.leave(tile)
    readonly property real minSide: 64
    readonly property real padX: 10
    implicitWidth: Math.max(minSide, col.implicitWidth + 2 * padX)
    implicitHeight: col.implicitHeight + padTop + padBottom

    Rectangle {
        id: ground
        width: tile.width
        height: tile.height
        radius: Tokens.inner
        color: Theme.alpha(Theme.fg, Tokens.hover * (hover.hovered && tile.usable ? 2 : 1))
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }

        Rectangle {
            anchors.fill: parent
            radius: Tokens.inner
            visible: tile.chosen
            color: Theme.fg
        }

        Column {
            id: col
            anchors.horizontalCenter: parent.horizontalCenter
            y: tile.padTop + (parent.height - tile.padTop - tile.padBottom - implicitHeight) / 2
            spacing: 2
            Glyph {
                visible: tile.glyph !== ""
                anchors.horizontalCenter: parent.horizontalCenter
                text: tile.glyph
                font.pixelSize: tile.glyphSize
                color: tile.chosen ? Theme.bg : Theme.fg
            }
            Txt {
                visible: tile.text !== ""
                anchors.horizontalCenter: parent.horizontalCenter
                text: tile.text
                size: Tokens.caption
                color: tile.chosen ? Theme.bg : Theme.fg
            }
        }
        HoverHandler {
            id: hover
            cursorShape: tile.usable ? Qt.PointingHandCursor : Qt.ArrowCursor
            onHoveredChanged: if (tile.shownTip !== "") hovered ? Tip.hover(tile, tile.shownTip) : Tip.leave(tile)
        }
        TapHandler { id: tap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: if (tile.usable) tile.clicked() }
    }

    FocusRing {
        visible: tile.activeFocus
        around: ground
        cornerRadius: Tokens.inner
    }
}
