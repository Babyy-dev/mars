pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: modes

    required property Power panel
    required property real columnWidth

    width: parent.width
    visible: modes.panel.hasModes

    Topic { id: cpu; name: modes.panel.inUse ? "power.cpu" : "" }

    Divider { section: true }
    Item {
        width: parent.width
        height: modeHead.implicitHeight + Tokens.powerSmallGap
        Txt { id: modeHead; role: "header"; text: "Power Mode" }
        Txt { x: parent.width - width; role: "meta"; text: modes.panel.modeState.note ?? "" }
    }
    Row {
        id: tiles
        spacing: Tokens.controlGap
        readonly property int n: modes.panel.hasModes ? modes.panel.modeState.profiles.length : 1
        Repeater {
            model: modes.panel.modeState.profiles ?? []
            Tile {
                required property var modelData
                objectName: "power.mode." + modelData.id
                width: (modes.columnWidth - (tiles.n - 1) * tiles.spacing) / tiles.n
                glyph: modelData.glyph
                glyphSize: Tokens.powerTileGlyph
                text: modelData.label
                tip: modelData.tooltip
                chosen: modelData.id === modes.panel.modeState.current
                onClicked: modes.panel.pickMode(modelData.id)
            }
        }
    }
    Txt {
        topPadding: Tokens.powerSmallGap
        visible: text !== ""
        role: "meta"
        num: true
        text: cpu.data.text ?? ""
    }
}
