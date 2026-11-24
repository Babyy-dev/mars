pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: footer

    required property FileBrowser browser
    required property string acceptText
    required property bool acceptable
    property var filters: []
    property int filterIndex: -1
    readonly property alias confirm: question
    readonly property bool confirming: question.asking
    signal accepted()
    signal cancelled()
    signal filterChosen(int index)
    signal foreverConfirmed(string token)

    implicitHeight: (confirming ? question.implicitHeight : cancelButton.height) + 2 * Tokens.pad

    function askDelete(paths: list<string>): void {
        const named = paths.length === 1 ? `“${Format.baseName(paths[0])}”` : `${paths.length} items`
        question.ask(`Delete ${named} for good? It skips the Trash and can't be undone.`, "Delete",
            () => footer.browser.run("files.delete", { paths: paths }, () => footer.browser.chosen = []),
            () => footer.browser.focusList())
    }
    function askForever(token: string, words: string): void {
        question.ask(words, "Delete", () => footer.foreverConfirmed(token), () => footer.browser.focusList())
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
        id: question
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: Tokens.pad
        anchors.verticalCenter: parent.verticalCenter
    }
}
