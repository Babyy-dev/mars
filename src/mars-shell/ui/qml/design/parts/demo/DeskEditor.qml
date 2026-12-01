pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: editor

    property var syntax: ({})
    readonly property int caretLine: 26
    readonly property real lineHeight: 21
    readonly property color crust: Theme.mix(Theme.bg, "black", 0.2)
    readonly property color mantle: Theme.mix(Theme.bg, "black", 0.1)
    readonly property color muted: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    readonly property var names: ({ kw: "keyword", fn: "function", str: "string", num: "number", type: "type", op: "operator", param: "parameter" })
    readonly property var fallback: ({ kw: Theme.purple, fn: Theme.accent, str: Theme.green, num: Theme.orange, type: Theme.yellow, op: Theme.teal, param: Theme.fg })
    readonly property var tree: [
        [0, "▾", "ui", ""], [1, "▾", "qml", ""], [2, "▾", "design", ""], [3, "", "Segmented.qml", "m sel"],
        [3, "", "SaveBar.qml", "u"], [3, "", "Tokens.qml", "m"], [2, "▸", "settings", ""], [2, "▸", "bar", ""],
        [1, "▸", "src", ""], [1, "", "feels.json", ""], [0, "▾", "core", ""], [1, "▸", "daemon", ""],
        [1, "▸", "proto", ""], [1, "", "Cargo.toml", ""], [0, "", "AGENTS.md", ""], [0, "", "README.md", ""]
    ]
    readonly property var source: [[["pragma", "kw"], [" ", ""], ["ComponentBehavior", "type"], [":", "op"], [" ", ""], ["Bound", "type"]], [["import", "kw"], [" ", ""], ["QtQuick", "type"]], [], [["Item", "type"], [" {", ""]], [["    ", ""], ["id", "param"], [":", "op"], [" segmented", ""]], [], [["    ", ""], ["property", "kw"], [" ", ""], ["var", "kw"], [" ", ""], ["choices", "param"], [":", "op"], [" []", ""]], [["    ", ""], ["property", "kw"], [" ", ""], ["string", "type"], [" chosen", ""]], [["    ", ""], ["signal", "kw"], [" ", ""], ["picked", "fn"], ["(", ""], ["string", "type"], [" key)", ""]], [], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["real", "type"], [" ", ""], ["inset", "param"], [":", "op"], [" ", ""], ["2", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["real", "type"], [" ", ""], ["padX", "param"], [":", "op"], [" ", ""], ["11", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["real", "type"], [" ", ""], ["padY", "param"], [":", "op"], [" ", ""], ["5", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["int", "type"], [" ", ""], ["chosenIndex", "param"], [":", "op"], [" choices", ""], [".", "op"], ["findIndex", "fn"], ["(choice ", ""], ["=>", "op"], [" choice", ""], [".", "op"], ["key ", ""], ["===", "op"], [" chosen)", ""]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["Item", "type"], [" ", ""], ["chosenItem", "param"], [":", "op"], [" chosenIndex ", ""], [">=", "op"], [" ", ""], ["0", "num"], [" ", ""], ["&&", "op"], [" buttons", ""], [".", "op"], ["count ", ""], [">", "op"], [" chosenIndex ", ""], ["?", "op"], [" buttons", ""], [".", "op"], ["itemAt", "fn"], ["(chosenIndex) ", ""], [":", "op"], [" ", ""], ["null", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["real", "type"], [" ", ""], ["chosenLeft", "param"], [":", "op"], [" chosenItem ", ""], ["?", "op"], [" row", ""], [".", "op"], ["x ", ""], ["+", "op"], [" chosenItem", ""], [".", "op"], ["x ", ""], [":", "op"], [" ", ""], ["0", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["real", "type"], [" ", ""], ["chosenRight", "param"], [":", "op"], [" chosenItem ", ""], ["?", "op"], [" row", ""], [".", "op"], ["x ", ""], ["+", "op"], [" chosenItem", ""], [".", "op"], ["x ", ""], ["+", "op"], [" chosenItem", ""], [".", "op"], ["width ", ""], [":", "op"], [" ", ""], ["0", "num"]], [["    ", ""], ["readonly", "kw"], [" ", ""], ["property", "kw"], [" ", ""], ["bool", "type"], [" ", ""], ["mapped", "param"], [":", "op"], [" visible ", ""], ["&&", "op"], [" ", ""], ["Window", "type"], [".", "op"], ["window ", ""], ["!==", "op"], [" ", ""], ["null", "num"], [" ", ""], ["&&", "op"], [" ", ""], ["Window", "type"], [".", "op"], ["window", ""], [".", "op"], ["visible", ""]], [], [["    ", ""], ["implicitWidth", "param"], [":", "op"], [" row", ""], [".", "op"], ["implicitWidth ", ""], ["+", "op"], [" ", ""], ["2", "num"], [" ", ""], ["*", "op"], [" inset", ""]], [["    ", ""], ["implicitHeight", "param"], [":", "op"], [" row", ""], [".", "op"], ["implicitHeight ", ""], ["+", "op"], [" ", ""], ["2", "num"], [" ", ""], ["*", "op"], [" inset", ""]], [], [["    ", ""], ["function", "kw"], [" ", ""], ["place", "fn"], ["()", ""], [":", "op"], [" ", ""], ["void", "type"], [" {", ""]], [["        ", ""], ["if", "kw"], [" (", ""], ["!", "op"], ["chosenItem)", ""]], [["            ", ""], ["return", "kw"]], [["        ", ""], ["const", "kw"], [" rightward ", ""], ["=", "op"], [" chosenLeft ", ""], [">", "op"], [" leftEdge", ""], [".", "op"], ["target", ""]], [["        leftEdge", ""], [".", "op"], ["feel ", ""], ["=", "op"], [" rightward ", ""], ["?", "op"], [" ", ""], ["Feels", "type"], [".", "op"], ["trail ", ""], [":", "op"], [" ", ""], ["Feels", "type"], [".", "op"], ["lead", ""]], [["        rightEdge", ""], [".", "op"], ["feel ", ""], ["=", "op"], [" rightward ", ""], ["?", "op"], [" ", ""], ["Feels", "type"], [".", "op"], ["lead ", ""], [":", "op"], [" ", ""], ["Feels", "type"], [".", "op"], ["trail", ""]], [["        ", ""], ["if", "kw"], [" (", ""], ["!", "op"], ["mapped ", ""], ["||", "op"], [" leftEdge", ""], [".", "op"], ["target ", ""], ["===", "op"], [" rightEdge", ""], [".", "op"], ["target) {", ""]], [["            leftEdge", ""], [".", "op"], ["jump", "fn"], ["(chosenLeft)", ""]], [["            rightEdge", ""], [".", "op"], ["jump", "fn"], ["(chosenRight)", ""]], [["            ", ""], ["return", "kw"]], [["        }", ""]], [["        leftEdge", ""], [".", "op"], ["target ", ""], ["=", "op"], [" chosenLeft", ""]], [["        rightEdge", ""], [".", "op"], ["target ", ""], ["=", "op"], [" chosenRight", ""]], [["    }", ""]]]

    function ink(kind: string): color {
        if (kind === "")
            return Theme.fg
        if (kind === "cm")
            return muted
        return syntax[names[kind]] ?? fallback[kind]
    }
    function dotOf(name: string): color {
        return name.endsWith(".qml") ? Theme.accentDim : name.endsWith(".toml") ? Theme.orange
             : name.endsWith(".json") ? Theme.purple : name.endsWith(".md") ? Theme.teal : "transparent"
    }
    function styled(spans: var): string {
        return spans.map(span => {
            const text = span[0].replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/ /g, "&nbsp;")
            const italic = span[1] === "cm" || span[1] === "param"
            return `<font color="${editor.ink(span[1])}">${italic ? "<i>" + text + "</i>" : text}</font>`
        }).join("")
    }

    Rectangle {
        id: title
        width: editor.width
        height: 34
        color: editor.crust
        Row {
            x: 14
            height: parent.height
            spacing: 16
            Repeater {
                model: ["File", "Edit", "Selection", "View", "Go"]
                DeskText {
                    required property string modelData
                    height: title.height
                    font.pixelSize: 12
                    color: Theme.alpha(Theme.fg, 0.7)
                    text: modelData
                }
            }
        }
        RoundedBox {
            anchors.centerIn: parent
            width: 340
            height: 22
            radius: 7
            color: Theme.alpha(Theme.fg, 0.07)
            DeskText {
                anchors.centerIn: parent
                font.pixelSize: 12
                color: Theme.alpha(Theme.fg, 0.65)
                text: "mars"
            }
        }
    }
    Rectangle {
        id: activity
        y: title.height
        width: 46
        height: editor.height - title.height - status.height
        color: editor.crust
        Column {
            y: 8
            Repeater {
                model: [Tokens.glyphFile, Tokens.glyphSearch, Tokens.glyphBranch, Tokens.glyphPlay, Tokens.glyphExtensions]
                Item {
                    id: activityIcon
                    required property string modelData
                    required property int index
                    width: 46
                    height: 44
                    Rectangle {
                        visible: activityIcon.index === 0
                        x: 0
                        y: 8
                        width: 2
                        height: parent.height - 16
                        color: Theme.accent
                    }
                    DeskText {
                        anchors.centerIn: parent
                        font.family: Tokens.fontGlyph
                        font.pixelSize: 22
                        color: activityIcon.index === 0 ? Theme.fgBright : Theme.alpha(Theme.fg, 0.45)
                        text: activityIcon.modelData
                    }
                }
            }
        }
    }
    Rectangle {
        id: side
        x: activity.width
        y: title.height
        width: 214
        height: activity.height
        color: editor.mantle
        Column {
            y: 10
            width: parent.width
            DeskText {
                x: 16
                height: 22
                font.pixelSize: 11
                font.weight: Font.DemiBold
                font.letterSpacing: 0.6
                color: Theme.alpha(Theme.fg, 0.6)
                text: "EXPLORER"
            }
            Repeater {
                model: editor.tree
                Rectangle {
                    id: file
                    required property var modelData
                    readonly property bool chosen: modelData[3].includes("sel")
                    readonly property color tone: modelData[3].includes("m") ? Theme.yellow : modelData[3].includes("u") ? Theme.green : Theme.alpha(Theme.fg, 0.85)
                    width: side.width
                    height: 22
                    color: chosen ? Theme.alpha(Theme.accent, 0.16) : "transparent"
                    Rectangle { visible: file.chosen; width: 1; height: parent.height; color: Theme.accent }
                    Row {
                        x: 10 + file.modelData[0] * 14
                        height: parent.height
                        spacing: 6
                        DeskText {
                            width: 10
                            height: parent.height
                            font.pixelSize: 10
                            color: Theme.alpha(Theme.fg, 0.5)
                            text: file.modelData[1]
                        }
                        RoundedBox {
                            visible: file.modelData[1] === ""
                            anchors.verticalCenter: parent.verticalCenter
                            width: 8
                            height: 8
                            radius: 2
                            color: editor.dotOf(file.modelData[2])
                        }
                        DeskText {
                            height: parent.height
                            font.pixelSize: 12
                            color: file.tone
                            text: file.modelData[2]
                        }
                    }
                    DeskText {
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        height: parent.height
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                        color: file.tone
                        text: file.modelData[3].includes("m") ? "M" : file.modelData[3].includes("u") ? "U" : ""
                    }
                }
            }
        }
    }
    Item {
        id: code
        x: side.x + side.width
        y: title.height
        width: editor.width - x
        height: activity.height
        clip: true
        Rectangle {
            id: tabs
            width: code.width
            height: 35
            color: editor.mantle
            Row {
                height: parent.height
                Repeater {
                    model: [["Segmented.qml", Theme.accentDim], ["Tokens.qml", Theme.accentDim], ["feels.json", Theme.purple]]
                    Rectangle {
                        id: tab
                        required property var modelData
                        required property int index
                        width: tabRow.implicitWidth + 32
                        height: tabs.height
                        color: index === 0 ? Theme.bg : "transparent"
                        Rectangle { visible: tab.index === 0; width: parent.width; height: 2; color: Theme.accent }
                        Row {
                            id: tabRow
                            x: 16
                            height: parent.height
                            spacing: 7
                            RoundedBox { anchors.verticalCenter: parent.verticalCenter; width: 8; height: 8; radius: 2; color: tab.modelData[1] }
                            DeskText {
                                height: parent.height
                                font.pixelSize: 12
                                color: tab.index === 0 ? Theme.fgBright : Theme.alpha(Theme.fg, 0.55)
                                text: tab.modelData[0]
                            }
                        }
                    }
                }
            }
        }
        DeskText {
            x: 16
            y: tabs.height
            height: 24
            font.pixelSize: 12
            textFormat: Text.StyledText
            color: Theme.alpha(Theme.fg, 0.55)
            text: `design › Segmented.qml › <font color="${editor.ink("type")}">Item</font> › <font color="${editor.ink("fn")}">place</font>`
        }
        Column {
            y: tabs.height + 24 + 6
            width: code.width - 72
            Repeater {
                model: editor.source
                Rectangle {
                    id: line
                    required property var modelData
                    required property int index
                    readonly property bool current: index + 1 === editor.caretLine
                    width: parent.width
                    height: editor.lineHeight
                    color: current ? Theme.alpha(Theme.surface, 0.45) : "transparent"
                    DeskText {
                        width: 44
                        height: parent.height
                        horizontalAlignment: Text.AlignRight
                        mono: true
                        font.pixelSize: 14
                        color: line.current ? Theme.fgBright : Theme.alpha(Theme.fg, 0.3)
                        text: line.index + 1
                    }
                    DeskText {
                        x: 62
                        height: parent.height
                        mono: true
                        font.pixelSize: 14
                        textFormat: Text.StyledText
                        text: editor.styled(line.modelData)
                    }
                }
            }
        }
    }
    Rectangle {
        id: status
        y: editor.height - height
        width: editor.width
        height: 24
        color: editor.crust
        Rectangle {
            width: remote.implicitWidth + 20
            height: parent.height
            color: Theme.accent
            DeskText { id: remote; anchors.centerIn: parent; font.pixelSize: 12; font.weight: Font.DemiBold; color: Theme.bg; text: "⟩⟨" }
        }
        Row {
            anchors.right: parent.right
            anchors.rightMargin: 12
            height: parent.height
            spacing: 14
            Repeater {
                model: ["Ln 26, Col 9", "Spaces: 4", "UTF-8", "QML", "Mars"]
                DeskText {
                    required property string modelData
                    height: status.height
                    font.pixelSize: 12
                    color: Theme.alpha(Theme.fg, 0.75)
                    text: modelData
                }
            }
        }
    }
}
