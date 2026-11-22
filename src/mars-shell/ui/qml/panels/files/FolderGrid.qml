pragma ComponentBehavior: Bound
import QtQuick

FolderView {
    id: folderGrid

    readonly property int nameLines: 2

    across: scroller.across

    function reveal(index: int): void { scroller.reveal(index) }
    function itemAt(index: int): Item { return scroller.itemAt(index) }

    ScrollGrid {
        id: scroller
        x: Tokens.pad
        width: folderGrid.width - 2 * Tokens.pad
        height: folderGrid.height
        cellWidth: Math.max(Tokens.pickerCell, width / Math.max(1, Math.floor(width / Tokens.pickerCell)))
        cellHeight: Tokens.pickerCellPicture + 2 * Tokens.pad + folderGrid.nameLines * Tokens.title + Tokens.small
        model: folderGrid.browser.rows
        delegate: Item {
            id: cell
            required property var row
            required property int index
            readonly property bool chosenHere: folderGrid.browser.isChosen(row.path)
            readonly property bool ticking: folderGrid.browser.multiple && row.matches && (hover.hovered || chosenHere)
            width: scroller.cellWidth
            height: scroller.cellHeight
            visible: row.id !== ""
            opacity: row.matches ? 1 : Tokens.disabledAlpha

            ChoiceTint {
                anchors.fill: parent
                anchors.margins: Tokens.menuPad / 2
                chosen: cell.chosenHere
                hovered: hover.hovered
                cursor: folderGrid.browser.cursor === cell.index
            }
            FilePicture {
                id: picture
                anchors.horizontalCenter: parent.horizontalCenter
                y: Tokens.pad
                size: Tokens.pickerCellPicture
                file: cell.row
            }
            RoundCheck {
                x: Tokens.inner
                y: Tokens.pad
                width: Tokens.pickerTick
                height: Tokens.pickerTick
                visible: cell.ticking
                chosen: cell.chosenHere
            }
            Txt {
                anchors.top: picture.bottom
                anchors.topMargin: Tokens.small
                x: Tokens.small
                width: cell.width - 2 * Tokens.small
                horizontalAlignment: Text.AlignHCenter
                size: Tokens.secondary
                wrapMode: Text.Wrap
                maximumLineCount: folderGrid.nameLines
                elide: Text.ElideRight
                text: cell.row.name
            }
            HoverHandler { id: hover }
            TapHandler {
                id: leftTap
                gesturePolicy: TapHandler.ReleaseWithinBounds
                acceptedButtons: Qt.LeftButton
                onTapped: (point, button) => {
                    cell.forceActiveFocus()
                    if (cell.ticking && point.position.y < Tokens.pad + Tokens.pickerTick && point.position.x < Tokens.inner + Tokens.pickerTick)
                        folderGrid.browser.toggle(cell.index)
                    else
                        folderGrid.browser.choose(cell.index, leftTap.point.modifiers)
                }
                onDoubleTapped: folderGrid.browser.open(cell.index)
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                acceptedButtons: Qt.RightButton
                onTapped: (point, button) => {
                    if (!cell.chosenHere)
                        folderGrid.browser.choose(cell.index, Qt.NoModifier)
                    folderGrid.browser.menu.popup(cell, point.position.x, point.position.y, folderGrid.browser.fileMenu.choicesFor(cell.row), "")
                }
            }
        }
    }

    EmptyState {
        anchors.centerIn: parent
        visible: folderGrid.browser.fileCount === 0 && text !== ""
        text: folderGrid.browser.emptyText
        tone: (folderGrid.browser.placeState.error ?? null) !== null ? "error" : "empty"
    }
}
