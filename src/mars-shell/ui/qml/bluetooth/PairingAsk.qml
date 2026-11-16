pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    required property var question
    readonly property string kind: question.kind
    readonly property bool typing: kind === "bt.pin" || kind === "bt.passkey"
    readonly property bool answerable: kind === "bt.confirm" || typing
    readonly property bool complete: typing ? field.text !== "" : true
    readonly property string deviceName: `“${question.name}”`
    readonly property var wording: ({
        "bt.confirm": `Check that ${deviceName} shows this code:`,
        "bt.passkey_shown": `Type this code on ${deviceName}, then press Return:`,
        "bt.pin_shown": `Type this PIN on ${deviceName}:`,
        "bt.pin": `Enter the PIN for ${deviceName}. It's often 0000 or 1234.`,
        "bt.passkey": `Enter the code ${deviceName} shows.`
    })

    signal answered(string text)
    signal cancelled()

    function focusAnswer(): void {
        if (typing)
            field.focusField()
        else if (kind === "bt.confirm")
            pair.forceActiveFocus()
    }

    spacing: Tokens.fieldGap

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: ask.wording[ask.kind] ?? ""
    }
    CodeLine {
        visible: !ask.typing
        code: ask.question.code ?? ""
        entered: ask.question.entered ?? 0
    }
    Field {
        id: field
        objectName: "bluetooth.ask.code"
        visible: ask.typing
        width: parent.width
        placeholder: ask.kind === "bt.passkey" ? "6-digit code" : "PIN"
        maxLength: ask.kind === "bt.passkey" ? 6 : 16
        input.inputMethodHints: ask.kind === "bt.passkey" ? Qt.ImhDigitsOnly : Qt.ImhNone
        onAccepted: if (ask.complete) ask.answered(text)
    }
    ActionPills {
        width: parent.width
        Button {
            objectName: "bluetooth.ask.cancel"
            text: "Cancel"
            onClicked: ask.cancelled()
        }
        Button {
            id: pair
            objectName: "bluetooth.ask.pair"
            kind: "primary"
            text: "Pair"
            visible: ask.answerable
            enabled: ask.complete
            onClicked: ask.answered(field.text)
        }
    }
}
