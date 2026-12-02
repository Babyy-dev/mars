pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    property string text
    property string action
    property string cancelText: "Cancel"
    property var whenAnswered: null
    property bool destroys: false
    property var waiting: []

    readonly property int askWidth: 380

    function ask(heading: string, words: string, actionName: string, then: var): void {
        put({ heading: heading, words: words, actionName: actionName, answered: ifConfirmed(then), destroying: false })
    }
    function askBeforeDestroying(heading: string, words: string, actionName: string, then: var): void {
        put({ heading: heading, words: words, actionName: actionName, answered: ifConfirmed(then), destroying: true })
    }
    function ifConfirmed(then: var): var {
        return confirmed => { if (confirmed) then() }
    }
    function askWithAnswer(heading: string, words: string, actionName: string, answered: var): void {
        put({ heading: heading, words: words, actionName: actionName, answered: answered, destroying: false })
    }
    function put(question: var): void {
        if (isOpen)
            waiting = waiting.concat([question])
        else
            show(question)
    }
    function show(question: var): void {
        destroys = question.destroying
        title = question.heading
        text = question.words
        action = question.actionName
        whenAnswered = question.answered
        open()
    }
    function showNext(): void {
        if (isOpen || waiting.length === 0)
            return
        const next = waiting[0]
        waiting = waiting.slice(1)
        show(next)
    }
    function settle(confirmed: bool): void {
        const answered = whenAnswered
        whenAnswered = null
        close()
        if (answered)
            answered(confirmed)
        showNext()
    }
    function withdraw(): void {
        settle(false)
    }
    function finish(confirmed: bool): void {
        if (isOpen)
            settle(confirmed)
    }

    cardWidth: askWidth
    firstFocus: destroys ? cancelButton : confirmButton
    onDismissed: settle(false)

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: dialog.text
    }
    buttons: [
        Button {
            id: cancelButton
            kind: "plain"
            filled: true
            text: dialog.cancelText
            onClicked: dialog.finish(false)
        },
        Button {
            id: confirmButton
            kind: dialog.destroys ? "plain" : "primary"
            filled: dialog.destroys
            tone: dialog.destroys ? "danger" : ""
            text: dialog.action
            onClicked: dialog.finish(true)
        }
    ]
}
