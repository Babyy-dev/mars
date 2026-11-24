pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pane

    required property FileBrowser browser
    readonly property list<var> chosenRows: browser.chosenFiles
    readonly property var file: chosenRows.length === 1 ? chosenRows[0] : null
    readonly property int fanned: 3
    readonly property FileLook looked: browser.looked
    readonly property bool lookedHere: file !== null && looked.path === file.path
    readonly property var details: lookedHere ? looked.details : null
    readonly property int nameLines: 3
    readonly property real valueShare: 0.7
    readonly property bool allFiles: chosenRows.every(row => row.kind !== "folder")
    readonly property string unpickableReason: {
        if (!file || file.matches !== false || browser.opensAsFolder(file) && browser.mode !== "folder")
            return ""
        if (browser.mode === "folder")
            return "Only folders can be chosen here"
        if (browser.mode !== "open")
            return ""
        const dot = file.name.lastIndexOf(".")
        return dot > 0 ? `This app can't open .${file.name.slice(dot + 1)} files` : "This app can't open this kind of file"
    }

    function facts(): list<var> {
        if (!details)
            return []
        const out = [["Kind", details.kind_text], ["Modified", Format.modified(details.modified)]]
        if (details.items !== null && details.items !== undefined)
            out.push(["Items", `${details.items}${details.items_more ? "+" : ""}`])
        else
            out.push(["Size", Format.bytes(details.size)])
        if (looked.dimensions !== "")
            out.push(["Dimensions", looked.dimensions])
        if (pane.file.where)
            out.push(["Where", pane.file.where])
        return out
    }

    Txt {
        anchors.centerIn: parent
        width: pane.width - 2 * Tokens.cardPad
        visible: pane.chosenRows.length === 0
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: "caption"
        text: pane.browser.mode === "folder" ? "Choose a folder, or open one and choose it" : "Select a file to see it here"
    }

    Column {
        visible: pane.chosenRows.length > 1
        x: Tokens.cardPad
        y: Tokens.cardPad
        width: pane.width - 2 * Tokens.cardPad
        spacing: Tokens.inner

        Item {
            width: parent.width
            height: Tokens.pickerPreviewPicture
            Repeater {
                model: pane.chosenRows.slice(0, pane.fanned)
                FilePicture {
                    required property var modelData
                    required property int index
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: (index - 1) * Tokens.pad
                    anchors.verticalCenterOffset: (1 - index) * Tokens.small
                    rotation: (index - 1) * Tokens.pickerFanDegrees
                    size: Tokens.pickerFanned
                    large: true
                    file: modelData
                }
            }
        }
        Txt {
            width: parent.width
            role: "strong"
            text: `${pane.chosenRows.length} ${pane.allFiles ? "files" : "items"}`
        }
        Txt {
            width: parent.width
            visible: pane.allFiles
            role: "sub"
            text: `${Format.bytes(pane.chosenRows.reduce((sum, row) => sum + (row.size ?? 0), 0))} in all`
        }
    }

    Column {
        visible: pane.file !== null
        x: Tokens.cardPad
        y: Tokens.cardPad
        width: pane.width - 2 * Tokens.cardPad
        spacing: Tokens.inner

        FileShow {
            width: parent.width
            looked: pane.looked
            file: pane.file
            size: Tokens.pickerPreviewPicture
            live: pane.visible && (pane.Window.window?.visible ?? false)
        }
        WrappedName {
            width: parent.width
            role: "strong"
            horizontalAlignment: Text.AlignHCenter
            lines: pane.nameLines
            name: pane.file?.name ?? ""
        }
        Txt {
            width: parent.width
            visible: pane.unpickableReason !== ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            role: "sub"
            text: pane.unpickableReason
        }
        Repeater {
            model: pane.facts()
            Item {
                id: fact
                required property var modelData
                width: parent.width
                height: value.implicitHeight
                Txt { role: "caption"; text: fact.modelData[0] }
                Txt {
                    id: value
                    anchors.right: parent.right
                    width: Math.min(implicitWidth, fact.width * pane.valueShare)
                    role: "sub"
                    color: Theme.fg
                    elide: Text.ElideLeft
                    text: fact.modelData[1]
                }
            }
        }
    }
}
