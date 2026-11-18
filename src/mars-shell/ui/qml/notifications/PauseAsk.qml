pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: ask

    property bool following: true
    readonly property var asked: askTopic.data
    readonly property bool asking: !!asked.asking && asked.where === "center"
    readonly property var workspaces: asked.workspaces ?? []
    property var leftOn: []
    property bool remember: false

    implicitHeight: grow.implicitHeight

    onAskingChanged: if (asking) {
        leftOn = []
        remember = false
    }

    function choose(service: string, pause: bool): void {
        leftOn = pause ? leftOn.filter(other => other !== service) : leftOn.concat([service])
    }
    function answer(): void {
        const answers = workspaces.map(workspace => ({ service: workspace.service, pause: leftOn.indexOf(workspace.service) < 0 }))
        Core.call("inbox.pause_answer", { answers: answers, remember: remember }, Core.logged("notifications: pause answer"))
    }

    Topic { id: askTopic; name: ask.following ? "inbox.pause_ask" : "" }

    Grow {
        id: grow
        width: ask.width
        open: ask.asking
        Column {
            width: grow.width
            Header {
                objectName: "notifications.pauseAsk"
                text: "Also pause Slack notifications?"
            }
            Group {
                width: parent.width
                Repeater {
                    model: ask.workspaces
                    SettingsRow {
                        id: workspaceRow
                        required property var modelData
                        title: modelData.title ?? ""
                        leadPicture: modelData.picture ?? ""
                        trail: Component {
                            PillRow {
                                choices: [{ key: "pause", name: "Pause" }, { key: "leave", name: "Not now" }]
                                chosen: ask.leftOn.indexOf(workspaceRow.modelData.service) < 0 ? "pause" : "leave"
                                onPicked: key => ask.choose(workspaceRow.modelData.service, key === "pause")
                            }
                        }
                    }
                }
            }
            Item {
                width: parent.width
                height: done.height + 2 * Tokens.controlGap
                CheckLine {
                    id: rememberLine
                    x: Tokens.pad - rememberLine.padX
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Remember my choice"
                    chosen: ask.remember
                    onToggled: ask.remember = !ask.remember
                }
                Button {
                    id: done
                    objectName: "notifications.pauseDone"
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    kind: "primary"
                    text: "Done"
                    onClicked: ask.answer()
                }
            }
        }
    }
}
