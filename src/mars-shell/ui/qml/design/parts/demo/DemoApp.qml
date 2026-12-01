pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: content

    required property string app
    property int typed: 0
    property bool marked: false

    readonly property real inset: 7
    readonly property real lineGap: 4
    readonly property real bit: 2
    readonly property real gutter: 5
    readonly property real bubbleThick: 8
    readonly property real avatar: 6
    readonly property real heroHeight: 18
    readonly property real addressThick: 6
    readonly property int markedWord: 2
    readonly property var code: [
        [0, [8, "purple"], [18, "fg"], [6, "teal"]],
        [6, [10, "accent"], [14, "fg"]],
        [6, [6, "purple"], [20, "yellow"], [8, "fg"]],
        [12, [16, "fg"], [10, "green"]],
        [12, [9, "teal"], [22, "fg"]],
        [6, [4, "fg"]],
        [0, [4, "fg"]],
        [0, [10, "purple"], [12, "accent"], [6, "fg"]],
        [6, [18, "fg"], [8, "orange"]],
        [6, [12, "green"], [14, "fg"]]
    ]
    readonly property var shell: [
        [[4, "green"], [14, "accent"], [22, "fg"]], [[30, "muted"]], [[24, "muted"]], [[34, "muted"]],
        [[4, "green"], [14, "accent"], [12, "fg"]], [[6, "teal"], [26, "muted"]], [[6, "teal"], [20, "muted"]],
        [[4, "green"], [14, "accent"]]
    ]
    readonly property var bubbles: [[false, 26], [true, 34], [false, 18], [false, 30], [true, 22], [false, 36], [true, 16]]
    readonly property list<real> words: [10, 6, 12, 8, 9]
    readonly property list<real> sidebar: [16, 12, 18, 10]
    readonly property list<real> article: [0.9, 0.7, 0.8, 0.5]
    readonly property list<real> entries: [18, 14, 20, 12, 16]
    readonly property string folderGlyph: Tokens.glyphFolder
    readonly property string lockGlyph: Tokens.glyphLocked

    function ink(name: string): color {
        return name === "purple" ? Theme.purple : name === "teal" ? Theme.teal : name === "accent" ? Theme.accent
             : name === "yellow" ? Theme.yellow : name === "green" ? Theme.green : name === "orange" ? Theme.orange
             : name === "muted" ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }

    Loader {
        anchors.fill: parent
        sourceComponent: content.app === "terminal" ? terminal : content.app === "chat" ? chat : content.app === "files" ? files
                       : content.app === "browser" ? browser : content.app === "vault" ? vault : editor
    }

    component Spans: Row {
        id: spanRow
        required property var parts
        spacing: content.bit
        Repeater {
            model: spanRow.parts
            SketchLine {
                required property var modelData
                length: modelData[0]
                color: content.ink(modelData[1])
            }
        }
    }

    Component {
        id: editor
        Item {
            Rectangle {
                width: content.gutter
                height: parent.height
                color: Theme.alpha(Theme.fg, Tokens.hover)
            }
            Column {
                x: content.gutter + content.inset - content.bit
                y: content.inset
                spacing: content.lineGap
                Repeater {
                    model: content.code
                    Spans {
                        required property var modelData
                        x: modelData[0]
                        parts: modelData.slice(1)
                    }
                }
                Row {
                    spacing: content.bit
                    Repeater {
                        model: content.typed
                        SketchLine {
                            required property int index
                            readonly property bool marked: content.marked && index === content.markedWord
                            length: content.words[index % content.words.length]
                            color: marked ? Theme.accent : Theme.fg
                        }
                    }
                    Rectangle {
                        visible: content.typed > 0
                        width: 1
                        height: content.lineGap + content.bit
                        color: Theme.accent
                    }
                }
            }
        }
    }

    Component {
        id: terminal
        Column {
            x: content.inset
            y: content.inset
            spacing: content.lineGap
            Repeater {
                model: content.shell
                Spans {
                    required property var modelData
                    parts: modelData
                }
            }
        }
    }

    Component {
        id: chat
        Column {
            x: content.inset
            y: content.inset
            width: parent.width - 2 * content.inset
            spacing: content.lineGap
            Repeater {
                model: content.bubbles
                SketchLine {
                    required property var modelData
                    x: modelData[0] ? parent.width - width : 0
                    length: modelData[1]
                    thick: content.bubbleThick
                    color: modelData[0] ? Theme.alpha(Theme.accent, Tokens.secondaryAlpha) : Theme.alpha(Theme.fg, Tokens.selected)
                }
            }
        }
    }

    Component {
        id: files
        Item {
            Column {
                x: content.inset
                y: content.inset
                spacing: content.lineGap
                Repeater {
                    model: content.sidebar
                    SketchLine {
                        required property real modelData
                        length: modelData
                        color: content.ink("muted")
                    }
                }
            }
            Grid {
                x: content.inset * 4
                y: content.inset
                columns: 3
                spacing: content.inset
                Repeater {
                    model: 6
                    Glyph {
                        text: content.folderGlyph
                        color: Theme.accent
                        font.pixelSize: Tokens.caption
                    }
                }
            }
        }
    }

    Component {
        id: browser
        Column {
            x: content.inset
            y: content.inset
            width: parent.width - 2 * content.inset
            spacing: content.lineGap
            SketchLine {
                length: parent.width
                thick: content.addressThick
                color: Theme.alpha(Theme.fg, Tokens.selected)
            }
            RoundedBox {
                width: parent.width
                height: content.heroHeight
                radius: content.bit
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: Theme.alpha(Theme.accent, Tokens.secondaryAlpha) }
                    GradientStop { position: 1; color: Theme.alpha(Theme.purple, Tokens.tertiaryAlpha) }
                }
            }
            Repeater {
                model: content.article
                SketchLine {
                    required property real modelData
                    length: parent.width * modelData
                    color: content.ink("muted")
                }
            }
        }
    }

    Component {
        id: vault
        Item {
            Column {
                x: content.inset
                y: content.inset
                spacing: content.lineGap
                Repeater {
                    model: content.entries
                    Row {
                        id: entry
                        required property real modelData
                        spacing: content.bit
                        SketchLine {
                            length: content.avatar
                            thick: content.avatar
                            color: Theme.alpha(Theme.accent, Tokens.secondaryAlpha)
                        }
                        SketchLine {
                            anchors.verticalCenter: parent.verticalCenter
                            length: entry.modelData
                            color: content.ink("muted")
                        }
                    }
                }
            }
            Glyph {
                anchors.centerIn: parent
                anchors.horizontalCenterOffset: content.inset * 2
                text: content.lockGlyph
                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
                font.pixelSize: Tokens.title
            }
        }
    }
}
