pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    required property var account
    property string note: ""
    property bool waiting: false
    signal cancelled()

    function signIn(): void {
        if (field.text === "" || waiting)
            return
        waiting = true
        note = ""
        Core.call("inbox.account_password", { service: account.name, password: field.text }, (ok, reply) => {
            ask.waiting = false
            if (!ok) {
                ask.note = reply.message ?? reply.code ?? ""
                field.input.forceActiveFocus()
            }
        })
    }

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.fieldGap
    bottomPadding: Tokens.askBelow
    Component.onCompleted: field.input.forceActiveFocus()

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: "This account has a password too: two-step verification is on."
    }
    Field {
        id: field
        width: parent.width
        password: true
        placeholder: "Password"
        onAccepted: ask.signIn()
    }
    Txt {
        width: parent.width
        visible: (ask.account.hint ?? "") !== ""
        role: "caption"
        wrapMode: Text.Wrap
        text: `Hint: ${ask.account.hint ?? ""}`
    }
    Txt {
        width: parent.width
        visible: ask.note !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: ask.note
    }
    Row {
        anchors.right: parent.right
        spacing: Tokens.markGap
        Button { kind: "plain"; filled: true; text: "Cancel"; onClicked: ask.cancelled() }
        Button {
            objectName: "inbox.password.sign_in"
            kind: "primary"
            text: "Sign In"
            enabled: field.text !== "" && !ask.waiting
            onClicked: ask.signIn()
        }
    }
}
