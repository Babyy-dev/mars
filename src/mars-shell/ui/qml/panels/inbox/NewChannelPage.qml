pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    required property string service
    property bool privately: false
    property bool making: false
    property string failed
    readonly property string named: nameField.text.trim()
    signal closed()
    signal made(string chat)

    function make(): void {
        if (named === "" || making)
            return
        making = true
        failed = ""
        Core.call("inbox.create_channel", { service: service, name: named, private: privately, about: about.text.trim() }, (ok, answer) => {
            page.making = false
            Core.logged("inbox: create_channel")(ok, answer)
            if (ok && (answer.chat ?? "") !== "")
                page.made(answer.chat)
            else if (ok)
                page.closed()
            else
                page.failed = `Couldn't make it: ${answer.msg ?? ""}`
        })
    }

    Component.onCompleted: nameField.focusField()

    Column {
        width: page.width
        spacing: Tokens.pad
        Txt {
            leftPadding: Tokens.messageGap
            role: "title"
            text: "New channel"
        }
        Field {
            id: nameField
            objectName: "inbox.newChannel.name"
            width: parent.width
            placeholder: "Name, like plan-budget"
            error: page.failed !== ""
            onTextChanged: page.failed = ""
            onAccepted: about.focusField()
        }
        Field {
            id: about
            objectName: "inbox.newChannel.about"
            width: parent.width
            placeholder: "What it's about (optional)"
            onAccepted: page.make()
        }
        Group {
            width: parent.width
            SettingsRow {
                lead: Tokens.glyphLocked
                title: "Private"
                sub: page.privately ? "Only people you add can find and read it" : "Anyone in the workspace can find and join it"
                trail: Component {
                    Switch {
                        objectName: "inbox.newChannel.private"
                        checked: page.privately
                        onToggled: on => page.privately = on
                    }
                }
            }
        }
        Txt {
            visible: page.failed !== ""
            width: parent.width
            leftPadding: Tokens.messageGap
            role: "error"
            text: page.failed
            wrapMode: Text.Wrap
        }
        Row {
            anchors.right: parent.right
            spacing: Tokens.controlGap
            Button {
                text: "Cancel"
                onClicked: page.closed()
            }
            Button {
                objectName: "inbox.newChannel.make"
                kind: "primary"
                enabled: page.named !== "" && !page.making
                text: page.making ? "Making…" : "Make channel"
                onClicked: page.make()
            }
        }
    }
}
