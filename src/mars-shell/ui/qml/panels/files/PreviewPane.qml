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
    readonly property real contentWidth: Math.min(width - 2 * Tokens.cardPad, Tokens.pickerPreviewMost)
    readonly property real pictureRatio: details?.width && details?.height ? details.width / details.height : 1
    readonly property int pictureSize: pictureRatio >= 1 ? Math.min(contentWidth, Tokens.pickerPreviewPictureMost * pictureRatio)
                                                         : Math.min(Tokens.pickerPreviewPictureMost, contentWidth / pictureRatio)
    readonly property string summary: {
        if (!details)
            return ""
        const amount = details.items !== null && details.items !== undefined
            ? `${details.items}${details.items_more ? "+" : ""} items`
            : Format.bytes(details.size)
        return `${details.kind_text} · ${amount}`
    }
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
        const out = [["Modified", Format.modified(details.modified)]]
        if (looked.dimensions !== "")
            out.push(["Dimensions", looked.dimensions])
        out.push(...Format.photoFacts(looked.photo))
        if (pane.file.where)
            out.push(["Where", pane.file.where])
        return out
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton && pane.chosenRows.length > 0)
                pane.browser.menu.popup(pane, mouse.x, mouse.y, pane.browser.fileMenu.choicesFor(pane.chosenRows[0]), "")
        }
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
        spacing: Tokens.groupGap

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
                    anchors.verticalCenterOffset: (1 - index) * Tokens.relatedGap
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
        x: (pane.width - width) / 2
        y: Tokens.cardPad
        width: pane.contentWidth
        spacing: Tokens.groupGap

        FileShow {
            width: parent.width
            looked: pane.looked
            file: pane.file
            nearby: pane.browser.beside(pane.file)
            size: pane.pictureSize
            pictureRatio: pane.pictureRatio
            live: pane.visible && (pane.Window.window?.visible ?? false)
        }
        Column {
            width: parent.width
            WrappedName {
                width: parent.width
                role: "strong"
                horizontalAlignment: Text.AlignHCenter
                lines: pane.nameLines
                name: pane.file?.name ?? ""
            }
            Txt {
                width: parent.width
                visible: pane.summary !== ""
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideMiddle
                role: "sub"
                text: pane.summary
            }
        }
        Txt {
            width: parent.width
            visible: pane.unpickableReason !== ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            role: "sub"
            text: pane.unpickableReason
        }
        Txt {
            width: parent.width
            topPadding: Tokens.groupGap
            visible: pane.details !== null
            role: "header"
            text: "Information"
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
