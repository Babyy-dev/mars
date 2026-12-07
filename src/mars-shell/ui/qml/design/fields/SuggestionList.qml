pragma ComponentBehavior: Bound
import QtQuick

ScrollBox {
    id: suggestions

    property var entries: []
    property int chosenIndex: 0
    signal picked(int index)

    readonly property real detailShare: 0.5

    visible: entries.length > 0
    height: visible ? implicitHeight : 0
    maxHeight: Tokens.suggestionRow * Tokens.suggestionRowsShown

    function steer(event: var): bool {
        if (!visible)
            return false
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            chosenIndex = (chosenIndex + (event.key === Qt.Key_Up ? -1 : 1) + entries.length) % entries.length
            intoView(chosenIndex * Tokens.suggestionRow, (chosenIndex + 1) * Tokens.suggestionRow, false)
        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            picked(Math.min(chosenIndex, entries.length - 1))
        } else {
            return false
        }
        event.accepted = true
        return true
    }

    onEntriesChanged: chosenIndex = 0

    Repeater {
        model: suggestions.entries
        delegate: ListRow {
            id: entry
            required property var modelData
            required property int index
            height: Tokens.suggestionRow
            padX: Tokens.gap
            selected: index === suggestions.chosenIndex
            onClicked: suggestions.picked(index)
            Row {
                width: parent.width
                height: parent.height
                spacing: Tokens.pad
                Avatar {
                    visible: entry.modelData.glyph === undefined
                    anchors.verticalCenter: parent.verticalCenter
                    size: Tokens.faceS
                    name: entry.modelData.face ?? entry.modelData.title
                }
                Txt {
                    visible: entry.modelData.glyph !== undefined
                    anchors.verticalCenter: parent.verticalCenter
                    width: Tokens.faceS
                    horizontalAlignment: Text.AlignHCenter
                    role: "emoji"
                    size: Math.round(Tokens.glyph * Tokens.emojiScale)
                    text: entry.modelData.glyph ?? ""
                }
                Txt {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - x - (detail.visible ? detail.width + parent.spacing : 0)
                    text: entry.modelData.title
                    elide: Text.ElideRight
                }
                Txt {
                    id: detail
                    visible: text !== ""
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, parent.width * suggestions.detailShare)
                    role: "sub"
                    text: entry.modelData.detail ?? ""
                    elide: Text.ElideMiddle
                }
            }
        }
    }
}
