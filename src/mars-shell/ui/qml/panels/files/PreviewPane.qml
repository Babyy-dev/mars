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
    readonly property string peek: lookedHere ? looked.peek : ""
    readonly property int nameLines: 3
    readonly property real valueShare: 0.7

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
            text: `${pane.chosenRows.length} files`
        }
        Txt {
            width: parent.width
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

        FilePicture {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: pane.peek === ""
            size: Tokens.pickerPreviewPicture
            large: true
            file: pane.looked.pictured(pane.file) ?? ({})
        }
        Txt {
            width: parent.width
            visible: pane.peek !== ""
            mono: true
            role: "sub"
            wrapMode: Text.WrapAnywhere
            maximumLineCount: Tokens.pickerPeekLines
            elide: Text.ElideRight
            text: pane.peek
        }
        Txt {
            width: parent.width
            role: "strong"
            wrapMode: Text.WrapAnywhere
            maximumLineCount: pane.nameLines
            elide: Text.ElideMiddle
            text: pane.file?.name ?? ""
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
