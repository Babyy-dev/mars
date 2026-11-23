pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: terminal

    property list<color> ansi: []
    property string scheme
    readonly property real lineHeight: 22
    readonly property real block: 26
    readonly property list<color> colours: ansi.length >= 16 ? ansi : [Theme.bgAlt, Theme.red, Theme.green, Theme.yellow, Theme.accentDim, Theme.purple, Theme.teal, Theme.fg,
        Theme.alpha(Theme.fg, Tokens.tertiaryAlpha), Theme.red, Theme.green, Theme.yellow, Theme.accentDim, Theme.purple, Theme.teal, Theme.fgBright]
    readonly property var prompt: [["~/mars", "blue"], [" on ", "muted"], ["⎇ main", "purple"], [" ❯ ", "green"]]
    readonly property var lines: [
        { prompt: true, spans: [[`mars-theme apply ${scheme}`, ""]] },
        { spans: [["  ✓", "green"], [" colours.toml      ", ""], ["15 colours · 4 springs", "muted"]] },
        { spans: [["  ✓", "green"], [" colors.css        ", ""], ["shell + GTK apps", "muted"]] },
        { spans: [["  ✓", "green"], [" vscode            ", ""], ["Mars", "muted"]] },
        { spans: [["  ✓", "green"], [" ghostty           ", ""], ["themes/mars", "muted"]] },
        { spans: [["  ✓", "green"], [" hyprland          ", ""], ["borders, shadows", "muted"]] },
        { spans: [["  ↻", "cyan"], [" shell reloaded in ", ""], ["182 ms", "yellow"]] },
        { prompt: true, spans: [["git status -s", ""]] },
        { spans: [[" M", "red"], [" ui/qml/design/Segmented.qml", ""]] },
        { spans: [[" M", "red"], [" ui/qml/design/Tokens.qml", ""]] },
        { spans: [["??", "green"], [" ui/qml/design/SaveBar.qml", ""]] },
        { prompt: true, spans: [["colors", ""]] }
    ]

    function ink(kind: string): color {
        return kind === "blue" ? colours[4] : kind === "purple" ? colours[5] : kind === "green" ? colours[2]
             : kind === "red" ? colours[1] : kind === "yellow" ? colours[3] : kind === "cyan" ? colours[6]
             : kind === "muted" ? colours[8] : Theme.fg
    }
    function styled(spans: var): string {
        return spans.map(span => `<font color="${terminal.ink(span[1])}">${span[0].replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/ /g, "&nbsp;")}</font>`).join("")
    }

    Column {
        x: 18
        y: 16
        Repeater {
            model: terminal.lines
            DeskText {
                required property var modelData
                height: terminal.lineHeight
                mono: true
                font.pixelSize: 14
                textFormat: Text.StyledText
                text: terminal.styled((modelData.prompt ? terminal.prompt : []).concat(modelData.spans))
            }
        }
        Repeater {
            model: 2
            Row {
                id: blocks
                required property int index
                x: 9
                height: terminal.lineHeight
                Repeater {
                    model: 8
                    Rectangle {
                        required property int index
                        anchors.verticalCenter: parent.verticalCenter
                        width: terminal.block
                        height: 18
                        color: terminal.colours[blocks.index * 8 + index]
                    }
                }
            }
        }
        Row {
            height: terminal.lineHeight
            DeskText {
                height: parent.height
                mono: true
                font.pixelSize: 14
                textFormat: Text.StyledText
                text: terminal.styled(terminal.prompt)
            }
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 9
                height: 18
                color: Theme.fg
            }
        }
    }
}
