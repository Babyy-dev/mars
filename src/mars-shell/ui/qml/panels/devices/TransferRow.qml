pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var modelData

    readonly property bool active: modelData.state === "sending" || modelData.state === "receiving"
    readonly property bool revealable: modelData.state === "done" && !modelData.sending

    readonly property string amount: !modelData.sized ? ""
        : modelData.state === "done" ? Format.bytes(modelData.total)
        : Format.bytesOf(modelData.done, modelData.total)

    signal folderAsked()

    size: "tall"
    lead: Tokens.glyphFile
    title: modelData.name || "Incoming File"
    sub: [modelData.detail ?? "", amount].filter(part => part !== "").join(" · ")
    subNum: true
    below: active ? progress : null
    trail: active ? cancel : revealable ? reveal : null

    Component {
        id: progress
        LevelBar {
            thick: Tokens.transferBar
            color: Theme.accent
            value: row.modelData.total > 0 ? row.modelData.done / row.modelData.total : 0
        }
    }
    Component {
        id: cancel
        Button {
            kind: "icon"
            glyph: Tokens.glyphClose
            onClicked: Core.call("link.cancel_transfer", { id: row.modelData.id }, Core.logged("link.cancel_transfer"))
        }
    }
    Component {
        id: reveal
        Button {
            text: "Show in Folder"
            onClicked: row.folderAsked()
        }
    }
}
