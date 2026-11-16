pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: emojiGrid

    required property Emoji panel

    height: panel.listHeight

    function toTop(): void {
        list.positionViewAtBeginning()
        list.contentY = list.originY
    }

    function reveal(row: int): void {
        const firstLine = row === 1 && panel.rows[0].kind === "header"
        const top = firstLine ? 0 : panel.lineTops[row]
        const shownFrom = Math.max(0, top - (top ? panel.headerHeight : 0))
        glide.intoView(list.originY + shownFrom, list.originY + panel.lineTops[row + 1])
    }

    Glide {
        id: glide
        flickable: list
    }

    Elastic {
        objectName: "emoji.grid"
        anchors.fill: parent
        visible: emojiGrid.panel.flat.length > 0
        flickable: list
        ListView {
            id: list
            width: emojiGrid.panel.cols * emojiGrid.panel.cell
            height: emojiGrid.panel.listHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            cacheBuffer: emojiGrid.panel.listCacheBuffer
            model: emojiGrid.panel.rows
            onMovementStarted: { glide.stop(); emojiGrid.panel.stripFor = -1 }
            delegate: Item {
                id: line
                required property var modelData
                required property int index
                width: list.width
                height: emojiGrid.panel.lineHeight(modelData.kind)
                Txt {
                    visible: line.modelData.kind === "header"
                    x: emojiGrid.panel.headerInset
                    height: emojiGrid.panel.headerHeight
                    role: "header"
                    text: line.modelData.title
                }
                Repeater {
                    model: line.modelData.cells
                    EmojiCell {
                        panel: emojiGrid.panel
                        lineStart: line.modelData.start
                        lineHeight: line.height
                        listWidth: list.width
                    }
                }
            }
        }
    }
    Rectangle {
        id: sticky
        readonly property int topRow: list.indexAt(0, list.contentY + 0.5)
        visible: emojiGrid.panel.flat.length > 0 && list.contentY - list.originY > 0.5
        width: parent.width
        height: emojiGrid.panel.headerHeight
        radius: Tokens.control
        color: Theme.alpha(Theme.bg, Tokens.stickyAlpha)
        Txt {
            x: emojiGrid.panel.headerInset
            height: parent.height
            role: "header"
            text: sticky.topRow >= 0 && sticky.topRow < emojiGrid.panel.rows.length ? emojiGrid.panel.rows[sticky.topRow].title : ""
        }
    }
    ScrollIndicator { flickable: list }
    Txt {
        visible: emojiGrid.panel.flat.length === 0
        anchors.centerIn: parent
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: "empty"
        text: emojiGrid.panel.emptyText
    }
    ToneStrip {
        panel: emojiGrid.panel
        grid: list
    }
}
