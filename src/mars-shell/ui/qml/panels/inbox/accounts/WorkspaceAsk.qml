pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    required property var account
    property string choosing: ""
    property string note: ""
    signal cancelled()

    readonly property var workspaces: account.workspaces ?? []

    function choose(workspace: var): void {
        if (workspace.taken || choosing !== "")
            return
        choosing = workspace.id
        note = ""
        Core.call("inbox.account_workspace", { service: account.name, id: workspace.id }, (ok, reply) => {
            ask.choosing = ""
            if (!ok)
                ask.note = reply.msg ?? reply.code ?? ""
        })
    }

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.fieldGap
    bottomPadding: Tokens.askBelow

    AskSteps {
        width: parent.width
        lines: ask.account.steps ?? []
    }
    Group {
        width: parent.width
        Repeater {
            model: ask.workspaces
            SettingsRow {
                id: workspaceRow
                required property var modelData
                objectName: "inbox.workspace." + (modelData.id ?? "")
                size: "tall"
                lead: ask.account.glyph ?? ""
                leadClass: "badge"
                leadTint: ask.account.tint ?? ""
                leadPicture: modelData.picture ?? ""
                title: modelData.name ?? ""
                sub: modelData.domain ?? ""
                value: modelData.taken ? "Already added" : ""
                enabled: !modelData.taken
                clickable: !modelData.taken && ask.choosing === ""
                busy: ask.choosing === modelData.id
                chevron: !modelData.taken
                onClicked: ask.choose(workspaceRow.modelData)
            }
        }
    }
    Txt {
        width: parent.width
        visible: ask.note !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: ask.note
    }
    Button {
        anchors.right: parent.right
        kind: "plain"
        filled: true
        text: "Cancel"
        onClicked: ask.cancelled()
    }
}
