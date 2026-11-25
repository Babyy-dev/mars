pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var modelData

    readonly property bool active: modelData.state === "sending" || modelData.state === "receiving"
    readonly property string saved: modelData.path ?? ""

    readonly property string amount: !modelData.sized ? ""
        : modelData.state === "done" ? Format.bytes(modelData.total)
        : Format.bytesOf(modelData.done, modelData.total)

    readonly property string ended: modelData.ended ? Format.recent(modelData.ended) : ""

    signal folderAsked()
    signal openAsked()

    size: "tall"
    lead: Tokens.glyphFile
    title: modelData.name || "Incoming File"
    titleLines: 2
    sub: [modelData.detail ?? "", amount, ended].filter(part => part !== "").join(" · ")
    subNum: true
    below: active ? progress : null
    trail: active ? cancel : saved !== "" ? savedActions : null
    clickable: saved !== ""
    onClicked: openAsked()

    Drag.dragType: Drag.Automatic
    Drag.supportedActions: Qt.CopyAction | Qt.MoveAction | Qt.LinkAction
    Drag.proposedAction: Qt.CopyAction
    Drag.mimeData: ({ "text/uri-list": Shell.fileUrl(saved).toString() })
    Drag.imageSource: picture.url
    Drag.hotSpot: picture.hotSpot
    Drag.active: lift.active && picture.ready

    DragHandler {
        id: lift
        target: null
        enabled: row.saved !== ""
    }
    CarriedPicture {
        id: picture
        wanted: lift.active
        files: [({ path: row.saved, name: row.modelData.name })]
    }

    function copy(): void {
        Core.call("fileops.clip", { paths: [saved] }, (ok, reply) => {
            if (ok)
                Shell.offerFiles(reply.types, saved)
        })
    }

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
        id: savedActions
        Row {
            CopyButton {
                onCopy: row.copy()
            }
            GlyphButton {
                glyph: Tokens.glyphFolderOutline
                tip: "Show in Folder"
                onClicked: row.folderAsked()
            }
        }
    }
}
