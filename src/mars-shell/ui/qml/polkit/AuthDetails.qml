pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: details

    required property var request
    required property var requester
    required property bool keyring
    required property bool opened
    readonly property string asked: !request ? "" : keyring ? request.keyring ?? "" : request.action ?? ""

    signal toggled()

    Item {
        width: details.width
        height: line.height + Tokens.authDetailsAbove
        visible: !!details.requester || !!(details.request && (details.request.action || details.request.keyring))
        DisclosureLine {
            id: line
            y: Tokens.authDetailsAbove
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Details"
            open: details.opened
            onToggled: details.toggled()
        }
    }
    Grow {
        width: details.width
        open: details.opened
        Column {
            width: parent.width
            topPadding: Tokens.authLineGap
            FactRow {
                visible: !!details.requester
                glyph: Tokens.glyphApps
                title: "App"
                value: details.requester ? details.requester.app ?? "None" : ""
            }
            FactRow {
                visible: !!details.requester
                glyph: Tokens.glyphTerminal
                title: "Process"
                value: details.requester ? `${details.requester.process} · ${details.requester.pid}` : ""
            }
            FactRow {
                id: command
                readonly property string full: details.request ? details.request.program ?? "" : ""
                visible: full !== ""
                glyph: Tokens.glyphTerminal
                title: "Command"
                value: full
                TipHover { text: command.full }
            }
            FactRow {
                visible: details.asked !== ""
                glyph: details.keyring ? Tokens.glyphKey : Tokens.glyphAdmin
                title: details.keyring ? "Keyring" : "Action"
                value: details.asked
            }
        }
    }
}
