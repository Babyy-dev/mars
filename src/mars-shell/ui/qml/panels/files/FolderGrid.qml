pragma ComponentBehavior: Bound
import QtQuick

FolderView {
    id: folderGrid

    readonly property int nameLines: 2
    readonly property int cell: browser.zoomed(Tokens.pickerCell)
    readonly property int pictureSize: browser.zoomed(Tokens.pickerCellPicture)

    across: scroller.across

    function reveal(index: int): void { scroller.reveal(index) }
    function itemAt(index: int): Item { return scroller.itemAt(index) }

    ScrollGrid {
        id: scroller
        x: Tokens.pad
        width: folderGrid.width - 2 * Tokens.pad
        height: folderGrid.height
        cellWidth: Math.max(folderGrid.cell, width / Math.max(1, Math.floor(width / folderGrid.cell)))
        cellHeight: folderGrid.pictureSize + 2 * Tokens.pad + folderGrid.nameLines * folderGrid.browser.zoomed(Tokens.title) + Tokens.relatedGap
        model: folderGrid.browser.rows
        delegate: FileItem {
            id: cell
            required property var row
            width: scroller.cellWidth
            height: scroller.cellHeight
            browser: folderGrid.browser
            file: row
            visible: row.id !== ""
            tintInset: Tokens.menuPad / 2
            tickReach: Qt.size(Tokens.groupGap + tick, Tokens.pad + tick)
            arrivingBox: Qt.rect((width - width * Tokens.arrivingCellLine) / 2, cellName.y + cellName.height,
                                 width * Tokens.arrivingCellLine, 0)
            nameSlot: renameSlot
            nameAlign: 0.5
            nameSize: cellName.size

            FilePicture {
                id: picture
                anchors.horizontalCenter: parent.horizontalCenter
                y: Tokens.pad
                size: folderGrid.pictureSize
                file: cell.row
                opacity: cell.arriving ? Tokens.disabledAlpha : 1
            }
            RoundCheck {
                x: Tokens.groupGap
                y: Tokens.pad
                width: cell.tick
                height: cell.tick
                visible: cell.ticking
                chosen: cell.chosenHere
                springs: folderGrid.browser.tapping
            }
            WrappedName {
                id: cellName
                anchors.top: picture.bottom
                anchors.topMargin: Tokens.relatedGap
                x: Tokens.relatedGap
                width: cell.width - 2 * Tokens.relatedGap
                horizontalAlignment: Text.AlignHCenter
                size: Tokens.secondary
                lines: folderGrid.nameLines
                name: cell.row.name
                visible: !cell.renamingHere
                opacity: cell.arriving ? Tokens.disabledAlpha : 1
            }
            Item {
                id: renameSlot
                anchors.top: cellName.top
                x: cellName.x
                width: cellName.width
                height: folderGrid.browser.zoomed(Tokens.title)
            }
        }
    }

    FolderState {
        anchors.centerIn: parent
        visible: folderGrid.browser.fileCount === 0 && due
        browser: folderGrid.browser
    }
}
