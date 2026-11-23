pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    property string text
    property string action
    property string cancelText: "Cancel"
    property var whenConfirmed: null
    signal cancelled()

    readonly property int askWidth: 380

    function ask(heading: string, words: string, actionName: string, then: var): void {
        title = heading
        text = words
        action = actionName
        whenConfirmed = then
        open()
    }
    function withdraw(): void {
        whenConfirmed = null
        close()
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
    }

    cardWidth: askWidth
    firstFocus: confirmButton
    onDismissed: {
        whenConfirmed = null
        cancelled()
    }

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: dialog.text
    }
    buttons: [
        Button {
            kind: "plain"
            filled: true
            text: dialog.cancelText
            onClicked: dialog.finish(false)
        },
        Button {
            id: confirmButton
            kind: "primary"
            text: dialog.action
            onClicked: dialog.finish(true)
        }
    ]
}
