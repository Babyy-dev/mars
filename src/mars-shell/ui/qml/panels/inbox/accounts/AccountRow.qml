pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: accountRow
    required property var account
    required property var keys
    required property Reorder order
    required property int place
    required property int count
    required property var spans
    signal removeAsked(Item button, var account)
    signal cancelled(var account)
    signal addAsked(var account)

    objectName: "inbox.account." + (account.name ?? "")
    size: "tall"
    lead: account.glyph ?? ""
    leadClass: "badge"
    leadTint: account.tint ?? ""
    leadPicture: account.picture ?? ""
    title: account.title ?? ""
    sub: account.sub ?? ""
    subTone: account.sub_error ? "danger" : ""
    extra: Component {
        Row {
            spacing: Tokens.pad
            KeyCombos {
                visible: accountRow.keys.length > 0
                anchors.verticalCenter: parent.verticalCenter
                combos: accountRow.keys
            }
            StateLine { dot: accountRow.account.dot === "alert" ? "danger" : accountRow.account.dot ?? ""; word: accountRow.account.word ?? "" }
        }
    }
    trail: Component {
        Row {
            spacing: Tokens.controlGap
            Loader {
                anchors.verticalCenter: parent.verticalCenter
                active: (accountRow.account.trail ?? "") !== ""
                sourceComponent: trailButton
            }
            ReorderHandle {
                anchors.verticalCenter: parent.verticalCenter
                order: accountRow.order
                row: accountRow
                index: accountRow.place
                count: accountRow.count
                spans: accountRow.spans
                corner: accountRow.groupCorner
            }
        }
    }
    below: account.ask === "scan" ? scanAsk
         : account.ask === "password" ? passwordAsk
         : account.ask === "sign_in" ? signInAsk
         : account.ask === "signed_out" ? signedOutAsk
         : account.ask === "workspace" ? workspaceAsk
         : account.ask === "zen" ? zenAsk : null

    Component {
        id: trailButton
        Button {
            id: button
            kind: "plain"
            filled: accountRow.account.trail === "Cancel"
            text: accountRow.account.trail ?? ""
            onClicked: accountRow.account.trail === "Cancel" ? accountRow.cancelled(accountRow.account)
                                                               : accountRow.removeAsked(button, accountRow.account)
        }
    }
    Component {
        id: scanAsk
        ScanAsk {
            account: accountRow.account
            onCancelled: accountRow.cancelled(accountRow.account)
        }
    }
    Component {
        id: passwordAsk
        PasswordAsk {
            account: accountRow.account
            onCancelled: accountRow.cancelled(accountRow.account)
        }
    }
    Component {
        id: signInAsk
        SignInAsk {
            account: accountRow.account
            onCancelled: accountRow.cancelled(accountRow.account)
        }
    }
    Component {
        id: workspaceAsk
        WorkspaceAsk {
            account: accountRow.account
            onCancelled: accountRow.cancelled(accountRow.account)
        }
    }
    Component {
        id: zenAsk
        ZenAsk {
            account: accountRow.account
            onCancelled: accountRow.cancelled(accountRow.account)
        }
    }
    Component {
        id: signedOutAsk
        SignedOutAsk {
            onRemoveAsked: button => accountRow.removeAsked(button, accountRow.account)
            onLinkAgain: accountRow.addAsked(accountRow.account)
        }
    }
}
