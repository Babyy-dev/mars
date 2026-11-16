pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: seekRow

    required property real position
    required property real length
    required property var levels
    required property bool hearing
    required property bool canSeek
    required property color waveColor
    signal scrubbed(real seconds)
    signal released(real seconds)

    readonly property int lineAt: 14
    readonly property int inset: 8
    readonly property int timesBelow: 18
    readonly property int timeSize: 16
    readonly property real timeAlpha: 0.7

    function clockText(seconds: real): string {
        const s = Math.max(0, Math.floor(seconds))
        const two = n => String(n).padStart(2, "0")
        const hours = Math.floor(s / 3600)
        return hours > 0 ? `${hours}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`
    }

    Item {
        x: seekRow.inset
        y: seekRow.lineAt - bar.lineY
        width: seekRow.width - 2 * seekRow.inset
        height: bar.implicitHeight

        MusicWave {
            anchors.fill: parent
            lineY: bar.lineY
            levels: seekRow.levels
            active: seekRow.hearing
            played: bar.fraction
            color: seekRow.waveColor
        }
        SeekBar {
            id: bar
            anchors.fill: parent
            enabled: seekRow.canSeek
            length: seekRow.length
            value: seekRow.position
            color: "white"
            onScrubbing: v => seekRow.scrubbed(v)
            onReleased: v => seekRow.released(v)
        }
    }

    Repeater {
        model: [false, true]
        Text {
            required property bool modelData
            x: modelData ? seekRow.width / 2 : 0
            y: seekRow.lineAt + seekRow.timesBelow
            width: seekRow.width / 2
            horizontalAlignment: modelData ? Text.AlignRight : Text.AlignLeft
            text: modelData ? (seekRow.length > 0 ? "-" + seekRow.clockText(seekRow.length - bar.shown) : "") : seekRow.clockText(bar.shown)
            color: Qt.rgba(1, 1, 1, seekRow.timeAlpha)
            font.family: Tokens.fontText
            font.pixelSize: seekRow.timeSize
            font.features: ({ "tnum": 1 })
            renderType: Text.NativeRendering
        }
    }
}
