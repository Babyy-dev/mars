pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: info

    required property var row
    readonly property int windowsShownMost: 6
    readonly property list<string> windows: (row.children ?? []).filter(child => child.kind === "window").map(child => child.name ?? "")
    readonly property int windowsLeft: Math.max(0, windows.length - windowsShownMost)
    readonly property int processes: row.processes ?? 0
    readonly property real lineWidth: width - 2 * padding

    width: Tokens.activityInfoWidth
    padding: Tokens.pad
    spacing: Tokens.controlGap

    Txt {
        width: info.lineWidth
        role: "strong"
        wrapMode: Text.Wrap
        text: `Force quit ${info.row.name ?? ""}?`
    }
    Txt {
        width: info.lineWidth
        role: "sub"
        wrapMode: Text.Wrap
        text: info.windows.length > 0 ? "These close at once, without saving." : "Unsaved work is lost."
    }
    Repeater {
        model: info.windows.slice(0, info.windowsShownMost)
        Row {
            id: windowLine
            required property string modelData
            spacing: Tokens.iconGap
            Glyph {
                id: windowGlyph
                anchors.verticalCenter: parent.verticalCenter
                text: Tokens.glyphWindows
            }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                width: info.lineWidth - windowGlyph.width - windowLine.spacing
                elide: Text.ElideRight
                text: windowLine.modelData
            }
        }
    }
    Txt {
        width: info.lineWidth
        visible: info.windowsLeft > 0
        role: "sub"
        text: `and ${info.windowsLeft} more ${info.windowsLeft === 1 ? "window" : "windows"}`
    }
    Txt {
        width: info.lineWidth
        visible: info.processes > 0
        role: "caption"
        wrapMode: Text.Wrap
        text: `${info.processes} ${info.processes === 1 ? "process stops" : "processes stop"} in all.`
    }
}
