pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: clashRow

    required property var clash
    required property string answer
    required property FileBrowser browser
    signal existingToggled()
    signal incomingToggled()

    readonly property bool renaming: clash.reason === "bad_name"
    readonly property var existing: clash.target
    readonly property var incoming: clash.source
    readonly property bool sameFile: existing !== null && clash.newer === "same" && existing.size === incoming.size
    readonly property bool focusInside: existingTile.activeFocus || incomingTile.activeFocus
    readonly property real halfWidth: (width - Tokens.gap) / 2

    function pictureOf(side: var): var {
        const listed = browser.rowAt(browser.rows.indexOf(browser.rowId(side.path)))
        if (listed && listed.path === side.path)
            return listed
        const mime = side.mime ?? ""
        const kind = side.kind === "folder" ? "folder"
                   : mime === "application/pdf" ? "pdf"
                   : ["image", "video", "audio", "text"].find(top => mime.startsWith(top + "/")) ?? "other"
        return { path: side.path, kind: kind, thumb: null,
                 image: side.image }
    }

    spacing: Tokens.small
    topPadding: Tokens.small

    Row {
        spacing: Tokens.gap
        Txt {
            role: "strong"
            elide: Text.ElideMiddle
            width: Math.min(implicitWidth, clashRow.width - (same.visible ? same.width + Tokens.gap : 0))
            text: clashRow.clash.name
        }
        Txt {
            id: same
            visible: clashRow.sameFile
            role: "caption"
            text: "Same size and date"
        }
    }
    Row {
        spacing: Tokens.gap
        Item {
            width: clashRow.halfWidth
            height: incomingTile.height
            CheckTile {
                id: existingTile
                visible: !clashRow.renaming
                width: parent.width
                chosen: clashRow.answer !== "replace"
                onToggled: clashRow.existingToggled()
                ClashSide {
                    file: clashRow.renaming ? null : clashRow.existing
                    picture: clashRow.renaming ? null : clashRow.pictureOf(clashRow.existing)
                    label: clashRow.clash.newer === "target" ? "Existing · newer" : "Existing"
                }
            }
            Txt {
                visible: clashRow.renaming
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                role: "sub"
                wrapMode: Text.Wrap
                text: "The drive can't hold this name"
            }
        }
        CheckTile {
            id: incomingTile
            width: clashRow.halfWidth
            chosen: clashRow.answer !== "skip"
            onToggled: clashRow.incomingToggled()
            ClashSide {
                file: clashRow.incoming
                picture: clashRow.pictureOf(clashRow.incoming)
                label: clashRow.renaming ? `As “${clashRow.clash.proposed}”`
                     : clashRow.clash.newer === "source" ? "Incoming · newer" : "Incoming"
            }
        }
    }
}
