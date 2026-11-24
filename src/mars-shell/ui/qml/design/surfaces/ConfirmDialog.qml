pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    property string text
    property string action
    property string cancelText: "Cancel"
    property var whenConfirmed: null
    property bool destroys: false
    property var waiting: []
    signal cancelled()

    readonly property int askWidth: 380

    function ask(heading: string, words: string, actionName: string, then: var): void {
        put({ heading: heading, words: words, actionName: actionName, then: then, destroying: false })
    }
    function askBeforeDestroying(heading: string, words: string, actionName: string, then: var): void {
        put({ heading: heading, words: words, actionName: actionName, then: then, destroying: true })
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
        whenConfirmed = question.then
        open()
    }
    function showNext(): void {
        if (isOpen || waiting.length === 0)
            return
        const next = waiting[0]
        waiting = waiting.slice(1)
        show(next)
    }
    function withdraw(): void {
        whenConfirmed = null
        close()
        showNext()
    }
    function finish(confirmed: bool): void {
        if (!isOpen)
            return
        const then = whenConfirmed
        whenConfirmed = null
        close()
        if (confirmed && then)
            then()
        else
            cancelled()
        showNext()
    }

    cardWidth: askWidth
    firstFocus: destroys ? cancelButton : confirmButton
    onDismissed: {
        whenConfirmed = null
        cancelled()
        showNext()
    }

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
