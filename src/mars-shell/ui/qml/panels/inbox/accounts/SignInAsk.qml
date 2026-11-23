pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    required property var account
    property string note: ""
    property bool waiting: false
    signal cancelled()

    readonly property bool filled: addressField.text.trim() !== "" && passwordField.text !== ""

    function signIn(): void {
        if (!filled || waiting)
            return
        waiting = true
        note = ""
        Core.call("inbox.account_sign_in", { service: account.name, address: addressField.text.trim(), password: passwordField.text }, (ok, reply) => {
            ask.waiting = false
            if (!ok) {
                ask.note = reply.msg ?? reply.code ?? ""
                passwordField.input.forceActiveFocus()
            }
        })
    }

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.fieldGap
    bottomPadding: Tokens.askBelow
    Component.onCompleted: {
        addressField.setText(account.hint ?? "")
        addressField.text === "" ? addressField.focusField() : passwordField.focusField()
    }

    AskSteps {
        width: parent.width
        lines: ask.account.steps ?? []
    }
    Field {
        id: addressField
        objectName: "inbox.sign_in.address"
        width: parent.width
        placeholder: "Gmail address"
        onAccepted: passwordField.focusField()
    }
    Field {
        id: passwordField
        objectName: "inbox.sign_in.password"
        width: parent.width
        password: true
        placeholder: "App password"
        onAccepted: ask.signIn()
    }
    Txt {
        width: parent.width
        visible: ask.note !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: ask.note
    }
    Row {
        anchors.right: parent.right
        spacing: Tokens.markGap
        Button { kind: "plain"; filled: true; text: "Cancel"; onClicked: ask.cancelled() }
        Button {
            objectName: "inbox.sign_in.go"
            kind: "primary"
            text: "Sign In"
            enabled: ask.filled && !ask.waiting
            onClicked: ask.signIn()
        }
    }
}
