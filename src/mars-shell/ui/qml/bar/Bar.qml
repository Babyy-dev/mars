pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: bar

    readonly property string connector: Shell.barOf !== "" ? Shell.barOf : output

    name: "bar"
    layer: LayerSurface.Top
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    implicitHeight: Tokens.barHeight
    exclusiveZone: Tokens.barHeight
    keyboard: LayerSurface.KeyboardNone
    shown: Shell.barVisible

    function has(topic: string): bool {
        return Core.catalog.indexOf(topic) >= 0
    }

    Topic { id: session; name: bar.has("session") ? "session" : "" }

    BarFace {
        id: face
        width: bar.width
        height: bar.height
        connector: bar.connector
        output: bar.output
        locked: bar.locked
        blurred: true
        onAnchorPlaced: (panel, anchor, atEnd) => Shell.registerIcon(bar.output, panel, anchor, atEnd)
    }

    readonly property bool locked: !!session.data.locked

    WorkspaceSwipe {
        output: bar.connector
        listening: !!face.strip
        onFollowed: (to, shift) => face.strip?.follow(String(to), Math.abs(shift))
        onReleased: face.strip?.release()
    }
}
