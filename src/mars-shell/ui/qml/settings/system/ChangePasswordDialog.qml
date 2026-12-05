pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    property string notice: ""
    property bool sending: false
    readonly property bool filled: current.text !== "" && fresh.text !== "" && again.text !== ""

    function ask(): void {
        clearAll()
        open()
    }
    function clearAll(): void {
        notice = ""
        current.clear()
        fresh.clear()
        again.clear()
    }
    function submit(): void {
        if (!filled || sending)
            return
        if (fresh.text !== again.text) {
            notice = "The new passwords don’t match."
            again.clear()
            again.focusField()
            shake()
            return
        }
        notice = ""
        sending = true
        Core.call("users.password", { old: current.text, new: fresh.text }, (ok, reply) => dialog.answered(ok, reply))
    }
    function answered(ok: bool, reply: var): void {
        sending = false
        if (ok) {
            clearAll()
            close()
            return
        }
        notice = Format.failure(reply)
        if (reply.code === "wrong_password") {
            current.clear()
            current.focusField()
        } else {
            fresh.clear()
            again.clear()
            fresh.focusField()
        }
        shake()
    }

    title: "Change password"
    firstFocus: current
    onDismissed: clearAll()

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: "If your keyring opens with your current password, it opens with the new one from now on."
    }
    Field {
        id: current
        objectName: "users.password.current"
        width: parent.width
        password: true
        placeholder: "Current password"
        enabled: !dialog.sending
        onAccepted: fresh.focusField()
    }
    Field {
        id: fresh
        objectName: "users.password.new"
        width: parent.width
        password: true
        placeholder: "New password"
        enabled: !dialog.sending
        onAccepted: again.focusField()
    }
    Field {
        id: again
        objectName: "users.password.again"
        width: parent.width
        password: true
        placeholder: "New password again"
        enabled: !dialog.sending
        onAccepted: dialog.submit()
    }
    Txt {
        width: parent.width
        height: Math.max(Tokens.authStatusHeight, implicitHeight)
        role: dialog.notice !== "" ? "danger" : "caption"
        wrapMode: Text.Wrap
        text: dialog.sending ? "Checking…" : dialog.notice
    }

    buttons: [
        Button {
            filled: true
            text: "Cancel"
            onClicked: dialog.dismiss()
        },
        Button {
            kind: "primary"
            text: "Change password"
            enabled: dialog.filled && !dialog.sending
            onClicked: dialog.submit()
        }
    ]
}
