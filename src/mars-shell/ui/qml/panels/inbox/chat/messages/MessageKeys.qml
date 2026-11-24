pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: keys

    property var keys: []
    property real floor: 0
    property real room: 0
    signal pressed(int row, int column)

    readonly property real keyPad: 28
    readonly property real natural: {
        let most = 0
        for (const line of keys.keys) {
            let w = (line.length - 1) * spacing
            for (const key of line)
                w += metrics.advanceWidth(key[0] ?? "") + keyPad
            most = Math.max(most, w)
        }
        return Math.ceil(most)
    }

    width: Math.min(room, Math.max(floor, natural))
    spacing: Tokens.chatMarkGap

    Txt { id: probe; visible: false }
    FontMetrics { id: metrics; font: probe.font }

    Repeater {
        model: keys.keys
        delegate: Row {
            id: line
            required property var modelData
            required property int index
            spacing: keys.spacing
            Repeater {
                model: line.modelData
                delegate: Button {
                    id: key
                    required property var modelData
                    required property int index
                    readonly property string url: modelData[1] ?? ""
                    width: Math.floor((keys.width - (line.modelData.length - 1) * line.spacing) / line.modelData.length)
                    most: width
                    height: Tokens.buttonHeight
                    filled: true
                    activeFocusOnTab: false
                    text: modelData[0] ?? ""
                    glyph: url !== "" ? Tokens.glyphLink : ""
                    onClicked: url !== "" ? Launch.call("spawn.open", { uri: url }, Core.logged("inbox: open a button's link"))
                                          : keys.pressed(line.index, key.index)
                    tip: key.url
                }
            }
        }
    }
}
