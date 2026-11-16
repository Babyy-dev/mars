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
            Repeater {
                model: ask.account.steps ?? []
                Row {
                    id: step
                    required property var modelData
                    required property int index
                    width: parent.width
                    Txt {
                        width: Tokens.askStepNumber
                        role: "strong"
                        num: true
                        color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
                        text: String(step.index + 1)
                    }
                    Txt {
                        width: parent.width - Tokens.askStepNumber
                        role: "sub"
                        wrapMode: Text.Wrap
                        text: step.modelData
                    }
                }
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
