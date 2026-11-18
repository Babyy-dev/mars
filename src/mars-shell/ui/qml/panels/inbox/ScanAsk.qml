pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: ask
    required property var account
    signal cancelled()

    spacing: Tokens.askStepsIndent
    bottomPadding: Tokens.askBelow

    QrTile {
        id: tile
        paper: true
        target: Tokens.qrScanTarget
        rows: ask.account.qr ?? []
    }
    Item {
        width: ask.width - tile.width - ask.spacing - Tokens.askSide
        height: tile.height
        Column {
            width: parent.width
            spacing: Tokens.askStepGap
            Txt { role: "title"; text: "Link with your phone" }
            AskSteps {
                width: parent.width
                lines: ask.account.steps ?? []
            }
        }
        Button {
            objectName: "inbox.scan.cancel"
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            kind: "plain"
            filled: true
            text: "Cancel"
            onClicked: ask.cancelled()
        }
    }
}
