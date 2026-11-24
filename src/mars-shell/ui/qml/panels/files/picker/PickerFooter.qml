pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: footer

    required property FileBrowser browser
    required property string acceptText
    required property bool acceptable
    property var filters: []
    property int filterIndex: -1
    property var choices: []
    property var choiceValues: ({})
    readonly property alias confirm: question
    readonly property bool confirming: question.asking
    signal accepted()
    signal cancelled()
    signal filterChosen(int index)
    signal choiceMade(string id, string value)
    signal foreverConfirmed(string token)

    readonly property real line: cancelButton.height
    implicitHeight: (confirming ? question.implicitHeight : Math.max(line, extras.height)) + 2 * Tokens.pad

    function askDelete(paths: list<string>): void {
        const named = paths.length === 1 ? `“${Format.baseName(paths[0])}”` : `${paths.length} items`
        question.ask(`Delete ${named} for good? It skips the Trash and can't be undone.`, "Delete",
            () => footer.browser.run("files.delete", { paths: paths }, () => footer.browser.chosen = []),
            () => footer.browser.focusList())
    }
    function askForever(token: string, words: string): void {
        question.ask(words, "Delete", () => footer.foreverConfirmed(token), () => footer.browser.focusList())
    }

    Item {
        id: bar
        visible: !footer.confirming
        anchors.fill: parent
        anchors.margins: Tokens.pad
        readonly property real leftRoom: Math.max(0, width - answers.width - Tokens.controlGap)

        Flow {
            id: extras
            width: bar.leftRoom
            spacing: Tokens.controlGap
            AppChoice {
                visible: footer.filters.length > 1
                height: footer.line
                menu: footer.browser.menu
                room: bar.leftRoom
                options: footer.filters.map((filter, index) => ({ id: String(index), label: filter.name }))
                value: String(footer.filterIndex)
                onPicked: option => footer.filterChosen(Number(option))
            }
            Item {
                visible: footer.filters.length === 1
                width: onlyFilter.width
                height: footer.line
                Txt {
                    id: onlyFilter
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, bar.leftRoom)
                    role: "sub"
                    elide: Text.ElideMiddle
                    text: footer.filters[0]?.name ?? ""
                }
            }
            Repeater {
                model: footer.choices
                AppChoice {
                    required property var modelData
                    height: footer.line
                    menu: footer.browser.menu
                    room: bar.leftRoom
                    label: modelData.label
                    options: modelData.options
                    value: footer.choiceValues[modelData.id] ?? ""
                    onPicked: option => footer.choiceMade(modelData.id, option)
                }
            }
        }
        Row {
            id: answers
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.bottomMargin: (footer.line - height) / 2
            spacing: Tokens.controlGap
            Button {
                id: cancelButton
                filled: true
                text: "Cancel"
                onClicked: footer.cancelled()
            }
            Button {
                kind: "primary"
                most: Tokens.pickerAcceptMost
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
