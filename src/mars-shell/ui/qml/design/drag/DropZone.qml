pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Shapes

Item {
    id: zone

    property string glyph
    property string text
    property bool busy: false
    signal clicked()
    signal dropped(string path)

    readonly property bool lit: hover.hovered || drop.containsDrag
    readonly property real padY: 24
    readonly property real dash: 4
    readonly property real line: 1.5
    readonly property real restAlpha: 0.22

    implicitHeight: column.implicitHeight + 2 * padY

    Rectangle {
        anchors.fill: parent
        radius: Tokens.inner
        color: zone.lit ? Theme.alpha(Theme.fg, Tokens.hover) : Theme.alpha(Theme.fg, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeWidth: zone.line
            strokeColor: zone.lit ? Theme.accent : Theme.alpha(Theme.fg, zone.restAlpha)
            strokeStyle: ShapePath.DashLine
            dashPattern: [zone.dash, zone.dash]
            fillColor: "transparent"
            PathRectangle {
                x: zone.line / 2
                y: zone.line / 2
                width: zone.width - zone.line
                height: zone.height - zone.line
                radius: Tokens.inner
            }
        }
    }
    Column {
        id: column
        anchors.centerIn: parent
        spacing: Tokens.controlGap
        Glyph {
            anchors.horizontalCenter: parent.horizontalCenter
            font.pixelSize: Tokens.glyphVacant
            color: Theme.accent
            text: zone.glyph
        }
        Txt {
            width: zone.width - 2 * Tokens.pad
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            role: "strong"
            text: zone.text
        }
        Spinner {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: zone.busy
            spinning: zone.busy
        }
    }

    DropArea {
        id: drop
        anchors.fill: parent
        keys: ["text/uri-list"]
        onDropped: event => {
            const local = event.urls.map(url => url.toString()).find(url => url.startsWith("file://"))
            if (local === undefined)
                return
            event.acceptProposedAction()
            zone.dropped(decodeURIComponent(local.slice("file://".length)))
        }
    }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: zone.clicked() }
}
