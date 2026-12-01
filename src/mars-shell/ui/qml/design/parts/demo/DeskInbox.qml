pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: inbox

    readonly property var chats: [
        ["Mom", "M", Theme.accent, Theme.green, "21:40", "Did you eat? Call me when you are free", 2, "", true],
        ["Mallory Smith", "MS", Theme.purple, Theme.green, "Work · 20:10", "Can we move the review to 4?", 1, "", false],
        ["College gang", "CG", Theme.yellow, Theme.green, "18:02", "Ivan: @Dave you coming Saturday?", 14, "at", false],
        ["mars-dev", "M", Theme.teal, Theme.accentDim, "17:48", "Pinned: round two numbers are in", 3, "q", false],
        ["Studio billing", "S", Theme.orange, Theme.orange, "16:05", "Invoice #2231 for November", 0, "", false]
    ]
    readonly property var bubbles: [
        [true, "Reached home, all good", "19:02 ✓✓"],
        [false, "Good. Did Olivia call you about Sunday?", "19:10"],
        [true, "Yes, lunch at 1", "19:11 ✓✓"],
        [false, "Did you eat? Call me when you are free", "21:40"]
    ]

    Item {
        id: list
        width: 262
        height: inbox.height
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.alpha(Theme.fg, 0.1) }
        Column {
            x: 8
            y: 12
            width: parent.width - 16
            spacing: 8
            DeskText {
                x: 6
                font.pixelSize: 15
                font.weight: Font.DemiBold
                color: Theme.fgBright
                text: "For you"
            }
            RoundedBox {
                x: 4
                width: parent.width - 8
                height: 28
                radius: 10
                color: Theme.alpha(Theme.fg, 0.07)
                DeskText { x: 10; height: parent.height; font.pixelSize: 12; color: Theme.alpha(Theme.fg, 0.45); text: "Search" }
            }
            Row {
                x: 4
                spacing: 5
                Repeater {
                    model: ["For you 9", "All 31", "Unread"]
                    RoundedBox {
                        id: chip
                        required property string modelData
                        required property int index
                        width: chipText.implicitWidth + 18
                        height: 24
                        radius: 12
                        color: index === 0 ? Theme.fg : Theme.alpha(Theme.fg, 0.07)
                        DeskText {
                            id: chipText
                            anchors.centerIn: parent
                            font.pixelSize: 12
                            font.weight: chip.index === 0 ? Font.DemiBold : Font.Normal
                            color: chip.index === 0 ? Theme.bg : Theme.fg
                            text: chip.modelData
                        }
                    }
                }
            }
            Repeater {
                model: inbox.chats
                RoundedBox {
                    id: chat
                    required property var modelData
                    width: parent.width
                    height: 56
                    radius: 14
                    color: modelData[8] ? Theme.alpha(Theme.fg, 0.12) : "transparent"
                    DeskFace {
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        initials: chat.modelData[1]
                        tone: chat.modelData[2]
                        service: chat.modelData[3]
                    }
                    Column {
                        x: 56
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - x - 8
                        spacing: 2
                        Item {
                            width: parent.width
                            height: 18
                            DeskText {
                                width: parent.width - when.implicitWidth - 6
                                height: parent.height
                                elide: Text.ElideRight
                                font.weight: Font.DemiBold
                                color: Theme.fgBright
                                text: chat.modelData[0]
                            }
                            DeskText {
                                id: when
                                anchors.right: parent.right
                                height: parent.height
                                font.pixelSize: 11
                                color: Theme.alpha(Theme.fg, 0.45)
                                text: chat.modelData[4]
                            }
                        }
                        Item {
                            width: parent.width
                            height: 17
                            DeskText {
                                width: parent.width - (count.visible ? count.width + 6 : 0)
                                height: parent.height
                                elide: Text.ElideRight
                                font.pixelSize: 12
                                color: Theme.alpha(Theme.fg, 0.6)
                                text: chat.modelData[5]
                            }
                            RoundedBox {
                                id: count
                                visible: chat.modelData[6] > 0
                                anchors.right: parent.right
                                width: Math.max(17, countText.implicitWidth + 10)
                                height: 17
                                radius: height / 2
                                color: chat.modelData[7] === "at" ? Theme.accent : chat.modelData[7] === "q" ? Theme.alpha(Theme.fg, 0.1) : Theme.fg
                                DeskText {
                                    id: countText
                                    anchors.centerIn: parent
                                    font.pixelSize: 10
                                    font.weight: Font.Bold
                                    color: chat.modelData[7] === "q" ? Theme.alpha(Theme.fg, 0.6) : Theme.bg
                                    text: chat.modelData[6]
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Item {
        x: list.width
        width: inbox.width - x
        height: inbox.height
        Item {
            id: head
            width: parent.width
            height: 58
            DeskFace { x: 14; anchors.verticalCenter: parent.verticalCenter; initials: "M"; tone: Theme.accent }
            Column {
                x: 62
                anchors.verticalCenter: parent.verticalCenter
                DeskText { font.pixelSize: 14; font.weight: Font.DemiBold; color: Theme.fgBright; text: "Mom" }
                DeskText { font.pixelSize: 12; color: Theme.green; text: "online" }
            }
            RoundedBox {
                anchors.right: parent.right
                anchors.rightMargin: 14
                anchors.verticalCenter: parent.verticalCenter
                width: service.implicitWidth + 16
                height: 20
                radius: 10
                color: Theme.alpha(Theme.green, 0.16)
                DeskText { id: service; anchors.centerIn: parent; font.pixelSize: 11; font.weight: Font.DemiBold; color: Theme.green; text: "WhatsApp" }
            }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.alpha(Theme.fg, 0.1) }
        }
        Column {
            x: 14
            y: head.height + 12
            width: parent.width - 28
            spacing: 6
            RoundedBox {
                anchors.horizontalCenter: parent.horizontalCenter
                width: day.implicitWidth + 18
                height: 20
                radius: 10
                color: Theme.alpha(Theme.fg, 0.07)
                DeskText { id: day; anchors.centerIn: parent; font.pixelSize: 11; color: Theme.alpha(Theme.fg, 0.45); text: "Today" }
            }
            Repeater {
                model: inbox.bubbles
                Item {
                    id: bubble
                    required property var modelData
                    width: parent.width
                    height: body.height
                    RoundedBox {
                        id: body
                        x: bubble.modelData[0] ? parent.width - width : 0
                        width: Math.min(parent.width * 0.72, words.implicitWidth + stamp.implicitWidth + 30)
                        height: words.implicitHeight + 14
                        radius: 14
                        color: bubble.modelData[0] ? Theme.alpha(Theme.accent, 0.2) : Theme.alpha(Theme.fg, 0.07)
                        DeskText {
                            id: words
                            x: 11
                            y: 7
                            width: parent.width - 30 - stamp.implicitWidth
                            wrapMode: Text.Wrap
                            font.pixelSize: 12
                            text: bubble.modelData[1]
                        }
                        DeskText {
                            id: stamp
                            anchors.right: parent.right
                            anchors.rightMargin: 11
                            anchors.bottom: parent.bottom
                            anchors.bottomMargin: 7
                            font.pixelSize: 10
                            color: bubble.modelData[0] ? Theme.accent : Theme.alpha(Theme.fg, 0.45)
                            text: bubble.modelData[2]
                        }
                    }
                }
            }
        }
        Row {
            x: 12
            y: inbox.height - 34 - 12
            spacing: 6
            RoundedBox {
                width: inbox.width - list.width - 24 - 40
                height: 34
                radius: 10
                color: Theme.alpha(Theme.fg, 0.07)
                DeskText { x: 12; height: parent.height; font.pixelSize: 12; color: Theme.alpha(Theme.fg, 0.45); text: "Message" }
            }
            RoundedBox {
                width: 34
                height: 34
                radius: 17
                color: Theme.fg
                DeskText { anchors.centerIn: parent; font.family: Tokens.fontGlyph; font.pixelSize: 15; color: Theme.bg; text: Tokens.glyphMic }
            }
        }
    }
}
