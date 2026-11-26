pragma ComponentBehavior: Bound
import QtQuick

FolderView {
    id: folderGrid

    readonly property int nameLines: 2
    readonly property int cell: browser.zoomed(Tokens.pickerCell)
    readonly property int pictureSize: browser.zoomed(Tokens.pickerCellPicture)
    readonly property int tick: browser.zoomed(Tokens.pickerTick)

    across: scroller.across

    function reveal(index: int): void { scroller.reveal(index) }
    function itemAt(index: int): Item { return scroller.itemAt(index) }

    ScrollGrid {
        id: scroller
        x: Tokens.pad
        width: folderGrid.width - 2 * Tokens.pad
        height: folderGrid.height
        cellWidth: Math.max(folderGrid.cell, width / Math.max(1, Math.floor(width / folderGrid.cell)))
        cellHeight: folderGrid.pictureSize + 2 * Tokens.pad + folderGrid.nameLines * folderGrid.browser.zoomed(Tokens.title) + Tokens.small
        model: folderGrid.browser.rows
        delegate: Item {
            id: cell
            required property var row
            required property int index
            readonly property bool chosenHere: folderGrid.browser.isChosen(row.path)
            readonly property var arriving: row.arriving ?? null
            readonly property bool ticking: folderGrid.browser.ticking && row.matches
            width: scroller.cellWidth
            height: scroller.cellHeight
            visible: row.id !== ""
            opacity: row.matches ? 1 : Tokens.disabledAlpha
            Accessible.role: Accessible.ListItem
            Accessible.name: cell.row.name
            Accessible.description: Format.fileKind(cell.row.kind)
            Accessible.selectable: true
            Accessible.selected: cell.chosenHere

            ChoiceTint {
                anchors.fill: parent
                anchors.margins: Tokens.menuPad / 2
                chosen: cell.chosenHere
                hovered: hover.hovered || cellCarry.hot
                cursor: folderGrid.browser.cursor === cell.index
            }
            FilePicture {
                id: picture
                anchors.horizontalCenter: parent.horizontalCenter
                y: Tokens.pad
                size: folderGrid.pictureSize
                file: cell.row
                opacity: cell.arriving ? Tokens.disabledAlpha : 1
            }
            RoundCheck {
                x: Tokens.inner
                y: Tokens.pad
                width: folderGrid.tick
                height: folderGrid.tick
                visible: cell.ticking
                chosen: cell.chosenHere
                springs: folderGrid.browser.tapping
            }
            WrappedName {
                id: cellName
                anchors.top: picture.bottom
                anchors.topMargin: Tokens.small
                x: Tokens.small
                width: cell.width - 2 * Tokens.small
                horizontalAlignment: Text.AlignHCenter
                size: Tokens.secondary
                lines: folderGrid.nameLines
                name: cell.row.name
                opacity: cell.arriving ? Tokens.disabledAlpha : 1
            }
            Loader {
                id: arrivingLine
                active: cell.arriving !== null
                anchors.top: cellName.bottom
                anchors.horizontalCenter: parent.horizontalCenter
                width: cell.width * Tokens.arrivingCellLine
                sourceComponent: ProgressLine {
                    width: arrivingLine.width
                    progress: cell.arriving?.fraction ?? 0
                }
            }
            FileCarry {
                id: cellCarry
                anchors.fill: parent
                browser: folderGrid.browser
                file: cell.row.id !== "" ? cell.row : null
                into: cell.row.kind === "folder" && !folderGrid.browser.inArchive ? cell.row.path : ""
            }
            HoverHandler { id: hover }
            TapHandler {
                id: leftTap
                gesturePolicy: TapHandler.ReleaseWithinBounds
                acceptedButtons: Qt.LeftButton
                onTapped: (point, button) => {
                    cell.forceActiveFocus()
                    if (cell.ticking && (point.device.type === PointerDevice.TouchScreen || point.position.y < Tokens.pad + folderGrid.tick && point.position.x < Tokens.inner + folderGrid.tick))
                        folderGrid.browser.toggle(cell.index)
                    else
                        folderGrid.browser.choose(cell.index, leftTap.point.modifiers)
                    if (cell.arriving)
                        folderGrid.browser.progressAsked(arrivingLine, cell.arriving.job, "")
                }
                onLongPressed: {
                    if (leftTap.point.device.type === PointerDevice.TouchScreen && folderGrid.browser.multiple)
                        folderGrid.browser.toggle(cell.index)
                }
                onDoubleTapped: folderGrid.browser.open(cell.index)
            }
            NewWindowTap {
                browser: folderGrid.browser
                folder: folderGrid.browser.opensInNewWindow(cell.row) ? cell.row.path : ""
            }
            SecondaryTap {
                holds: !folderGrid.browser.multiple
                onAsked: (x, y) => folderGrid.browser.showMenu(cell.index, cell.row, cell, x, y)
            }
        }
    }

    FolderState {
        anchors.centerIn: parent
        visible: folderGrid.browser.fileCount === 0 && due
        browser: folderGrid.browser
    }
}
