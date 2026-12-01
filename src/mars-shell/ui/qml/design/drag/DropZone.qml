pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Shapes

Item {
    id: zone

    property string glyph
    property string text
    property bool busy: false
    property bool bare: false
    signal clicked()
    signal dropped(string path)

    readonly property bool lit: !bare && hover.hovered || drop.containsDrag
    readonly property real padY: 24
    readonly property real dash: 4
    readonly property real line: 1.5
    readonly property real restAlpha: 0.22

    implicitHeight: bare ? 0 : column.implicitHeight + 2 * padY

    RoundedBox {
        id: ground
        anchors.fill: parent
        Concentric.minimum: Tokens.control
        radius: Concentric.largest
        color: zone.lit ? Theme.alpha(Theme.fg, Tokens.hover) : Theme.alpha(Theme.fg, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Shape {
        anchors.fill: parent
        visible: !zone.bare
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
                radius: ground.radius
            }
        }
    }
    Column {
        id: column
        anchors.centerIn: parent
        visible: !zone.bare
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
            const local = Array.from(event.urls).map(url => Shell.localPath(url)).find(path => path !== "")
            if (local === undefined)
                return
            event.acceptProposedAction()
            zone.dropped(local)
        }
    }
    HoverHandler { id: hover; enabled: !zone.bare; cursorShape: Qt.PointingHandCursor }
    TapHandler { enabled: !zone.bare; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: zone.clicked() }
}
