pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: face

    required property var lyrics
    required property real position
    required property real flipped

    readonly property string state: lyrics.state ?? ""
    readonly property bool synced: state === "synced" || state === "words"
    readonly property bool missing: state === "none" || state === "missing"
    readonly property var lines: synced ? (lyrics.lines ?? []) : (lyrics.plain ?? [])
    readonly property int current: synced ? lineAt(position + (lyrics.lead ?? 0)) : -1
    readonly property int pad: 36
    readonly property int gap: 14
    readonly property int lineSize: 28
    readonly property int emptySize: 24
    readonly property real anchorShare: 0.36
    readonly property real otherAlpha: 0.45
    readonly property real emptyAlpha: 0.6
    readonly property real fadeShare: 0.14
    readonly property int jumpPastLines: 3

    function lineAt(seconds: real): int {
        let low = 0, high = lines.length
        while (low < high) {
            const middle = (low + high) >> 1
            if (lines[middle].t <= seconds)
                low = middle + 1
            else
                high = middle
        }
        return low - 1
    }
    function offsetOf(at: real): real {
        const base = Math.max(0, Math.floor(at))
        const row = rows.itemAt(base)
        if (!row)
            return 0
        return row.y + (at - base) * (row.height + gap)
    }
    function follow(): void {
        if (flipped <= 0.01 || Math.abs(scroll.value - current) > jumpPastLines)
            scroll.jump(current)
        else
            scroll.target = current
    }

    onCurrentChanged: follow()
    onLinesChanged: scroll.jump(current)

    Spring { id: scroll; feel: Feels.glide }

    Text {
        anchors.centerIn: parent
        width: face.width - 2 * face.pad
        visible: face.missing
        text: "No lyrics for this one"
        color: Qt.rgba(1, 1, 1, face.emptyAlpha)
        font.family: Tokens.fontText
        font.pixelSize: face.emptySize
        font.weight: Font.Bold
        horizontalAlignment: Text.AlignHCenter
        renderType: Text.NativeRendering
    }

    FadeEdges {
        anchors.fill: parent
        fade: face.height * face.fadeShare
        visible: !face.missing

        Column {
            x: face.pad
            y: face.synced ? face.height * face.anchorShare - face.offsetOf(Math.max(0, scroll.value)) : face.pad
            width: face.width - 2 * face.pad
            spacing: face.gap

            Repeater {
                id: rows
                model: face.lines
                Text {
                    required property var modelData
                    required property int index
                    width: parent.width
                    text: (modelData.text ?? "") !== "" ? modelData.text : "♪"
                    color: Qt.rgba(1, 1, 1, !face.synced || index === face.current ? 1 : face.otherAlpha)
                    font.family: Tokens.fontText
                    font.pixelSize: face.lineSize
                    font.weight: Font.Bold
                    wrapMode: Text.Wrap
                    renderType: Text.NativeRendering
                }
            }
        }
    }
}
