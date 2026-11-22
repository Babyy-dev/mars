pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: footer

    required property FileBrowser browser
    required property string acceptText
    required property bool acceptable
    property var filters: []
    property int filterIndex: -1
    property list<string> deleting: []
    readonly property bool confirming: deleting.length > 0
    readonly property string deletingName: deleting.length === 1 ? `“${deleting[0].slice(deleting[0].lastIndexOf("/") + 1)}”`
                                                                 : `${deleting.length} items`
    signal accepted()
    signal cancelled()
    signal filterChosen(int index)

    implicitHeight: cancelButton.height + 2 * Tokens.pad

    function askDelete(paths: list<string>): void { deleting = paths }
    function deleteForGood(): void {
        const paths = deleting
        deleting = []
        browser.run("files.delete", { paths: paths }, () => footer.browser.chosen = [])
    }
    function filterChoices(): list<var> {
        return filters.map((filter, index) => [filter.name, () => footer.filterChosen(index)].concat(index === filterIndex ? ["current"] : []))
    }

    Item {
        visible: !footer.confirming
        anchors.fill: parent
        anchors.margins: Tokens.pad

        Button {
            id: filterButton
            visible: footer.filters.length > 1
            anchors.verticalCenter: parent.verticalCenter
            glyph: Tokens.glyphDown
            text: footer.filters[footer.filterIndex]?.name ?? ""
            onClicked: footer.browser.menu.over(filterButton, footer.filterChoices(), "")
        }
        Row {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            spacing: Tokens.controlGap
            Button {
                id: cancelButton
                filled: true
                text: "Cancel"
                onClicked: footer.cancelled()
            }
            Button {
                kind: "primary"
                enabled: footer.acceptable
                text: footer.acceptText
                onClicked: footer.accepted()
            }
        }
    }

    InlineConfirm {
        visible: footer.confirming
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: Tokens.pad
        anchors.verticalCenter: parent.verticalCenter
        question: `Delete ${footer.deletingName} for good? It skips the Trash and can't be undone.`
        keepText: "Keep it"
        actionText: "Delete"
        onKept: footer.deleting = []
        onConfirmed: footer.deleteForGood()
    }
}
