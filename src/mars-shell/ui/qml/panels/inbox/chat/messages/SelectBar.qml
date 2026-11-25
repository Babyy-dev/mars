pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar

    required property ChatView chatView

    readonly property int count: chatView.selectedCount
    readonly property bool any: count > 0

    implicitHeight: lead.implicitHeight + 2 * Tokens.pad

    function askDelete(anchor: Item): void {
        const whom = [["Delete for me", () => bar.chatView.deleteSelected(false), "danger"]]
        if (bar.chatView.selectedAllDeletableByAll())
            whom.unshift(["Delete for everyone", () => bar.chatView.deleteSelected(true), "danger"])
        menu.over(anchor, whom, bar.count === 1 ? "Delete this message?" : `Delete ${bar.count} messages?`)
    }

    Row {
        id: lead
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        leftPadding: Tokens.pad
        spacing: Tokens.controlGap
        Button {
            kind: "icon"
            glyph: Tokens.glyphClose
            tip: "Cancel"
            onClicked: bar.chatView.clearSelecting()
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            role: "strong"
            text: bar.count === 1 ? "1 selected" : `${bar.count} selected`
        }
    }
    Row {
        id: actions
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        rightPadding: Tokens.pad
        spacing: Tokens.controlGap
        Button {
            rounded: true
            text: "Forward"
            enabled: bar.any
            onClicked: bar.chatView.forwardSelected()
        }
        Button {
            rounded: true
            text: "Copy"
            enabled: bar.any
            onClicked: bar.chatView.copySelected()
        }
        Button {
            rounded: true
            text: bar.chatView.selectedAllStarred() ? "Unstar" : "Star"
            enabled: bar.any
            onClicked: bar.chatView.starSelected()
        }
        Button {
            id: del
            rounded: true
            tone: "danger"
            text: "Delete"
            enabled: bar.any
            onClicked: bar.askDelete(del)
        }
    }
    Menu { id: menu }
}
