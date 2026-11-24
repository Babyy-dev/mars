pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: confirm

    property string question: ""
    property string keepText: "Cancel"
    property string actionText
    property var whenConfirmed: null
    property var focusBack: null
    readonly property bool asking: question !== ""

    visible: asking
    implicitHeight: Math.max(words.implicitHeight, answers.implicitHeight)

    function ask(words: string, action: string, then: var, back: var): void {
        question = words
        actionText = action
        whenConfirmed = then
        focusBack = back
        keep.forceActiveFocus()
    }
    function clear(): var {
        const back = focusBack
        question = ""
        whenConfirmed = null
        focusBack = null
        return back
    }
    function withdraw(): void {
        const held = activeFocus
        const back = clear()
        if (held)
            back()
    }
    function answer(confirmed: bool): void {
        const then = whenConfirmed
        const back = clear()
        back()
        if (confirmed)
            then()
    }

    Txt {
        id: words
        anchors.left: parent.left
        anchors.right: answers.left
        anchors.rightMargin: Tokens.controlGap
        anchors.verticalCenter: parent.verticalCenter
        role: "sub"
        wrapMode: Text.Wrap
        text: confirm.question
    }
    Row {
        id: answers
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.controlGap
        Button {
            id: keep
            kind: "primary"
            text: confirm.keepText
            onClicked: confirm.answer(false)
        }
        Button {
            filled: true
            tone: "danger"
            text: confirm.actionText
            onClicked: confirm.answer(true)
        }
    }
}
