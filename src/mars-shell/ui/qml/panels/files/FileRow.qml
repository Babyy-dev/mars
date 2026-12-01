pragma ComponentBehavior: Bound
import QtQuick

FileItem {
    id: line

    property bool compact: false
    property list<real> widths: []
    readonly property int lead: browser.zoomed(Tokens.pickerLead)

    height: browser.zoomed(compact ? Tokens.pickerColumnRow : Tokens.pickerRow)
    tickReach: Qt.size(Tokens.relatedGap + lead, height)
    arrivingBox: Qt.rect(cells.x + nameText.x, (height + nameText.height) / 2, Math.min(nameText.width, Tokens.arrivingLineMost), 0)
    nameSlot: renameSlot

    Row {
        id: cells
        x: Tokens.relatedGap
        width: line.width - 2 * Tokens.relatedGap
        height: line.height
        spacing: Tokens.trailGap
        opacity: line.arriving ? Tokens.disabledAlpha : 1

        Item {
            id: nameCell
            width: line.compact ? cells.width - (chevron.visible ? Tokens.iconSize + cells.spacing : 0)
                                : line.widths[0] ?? cells.width
            height: line.height

            FilePicture {
                anchors.verticalCenter: parent.verticalCenter
                file: line.file
                size: line.lead
                visible: !line.ticking
            }
            RoundCheck {
                anchors.verticalCenter: parent.verticalCenter
                x: (line.lead - line.tick) / 2
                width: line.tick
                height: line.tick
                visible: line.ticking
                chosen: line.chosenHere
                springs: line.browser.tapping
            }
            Txt {
                id: nameText
                x: line.lead + Tokens.iconGap
                width: nameCell.width - x
                anchors.verticalCenter: parent.verticalCenter
                visible: !line.renamingHere
                horizontalAlignment: Text.AlignLeft
                text: line.file.name ?? ""
                elide: Text.ElideMiddle
            }
            Item {
                id: renameSlot
                x: nameText.x
                width: nameText.width
                height: parent.height
            }
        }
        Txt {
            width: line.widths[1] ?? 0
            visible: !line.compact && line.widths.length > 1
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            num: true
            elide: Text.ElideRight
            text: !line.arriving ? Format.modified(line.file.modified) : line.arriving.fraction > 0 ? "Copying" : "Waiting"
        }
        Txt {
            width: line.widths[2] ?? 0
            visible: !line.compact && line.widths.length > 2
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            num: true
            horizontalAlignment: Text.AlignRight
            text: line.file.size === null || line.file.size === undefined ? "" : Format.bytes(line.file.size)
        }
        Txt {
            width: line.widths[3] ?? 0
            visible: !line.compact && line.widths.length > 3
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            elide: Text.ElideRight
            text: line.file.where ?? Format.fileKind(line.file.kind)
        }
        Glyph {
            id: chevron
            visible: line.compact && line.browser.opensAsFolder(line.file)
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.iconSize
            text: Tokens.glyphNext
            font.pixelSize: Tokens.iconSize
            opacity: Tokens.quietAlpha
        }
    }
}
