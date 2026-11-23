pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    required property var account
    property bool asking: false
    signal cancelled()

    readonly property string slackAddress: "https://app.slack.com"

    function tryAgain(): void {
        asking = true
        Core.call("inbox.reload", { topic: "inbox.accounts" }, (ok, reply) => {
            ask.asking = false
            Core.logged("inbox: reload the accounts")(ok, reply)
        })
    }

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.fieldGap
    bottomPadding: Tokens.askBelow

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: "Zen has no Slack workspace signed in. Sign in there first, then try again."
    }
    AskSteps {
        width: parent.width
        lines: ask.account.steps ?? []
    }
    Row {
        anchors.right: parent.right
        spacing: Tokens.markGap
        Button { kind: "plain"; filled: true; text: "Cancel"; onClicked: ask.cancelled() }
        Button {
            kind: "plain"
            filled: true
            text: ask.asking ? "Looking…" : "Try Again"
            enabled: !ask.asking
            onClicked: ask.tryAgain()
        }
        Button {
            objectName: "inbox.zen.open"
            kind: "primary"
            text: "Open Slack in Zen"
            onClicked: Launch.call("spawn.open", { uri: ask.slackAddress }, Core.logged("inbox: open Slack"))
        }
    }
}
