pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    required property FileBrowser browser
    required property var file
    required property int index
    property bool compact: false
    property list<real> widths: []
    property bool ancestor: false
    property bool chosenHere: browser.isChosen(file.path)
    property bool picks: false
    readonly property bool hovered: hover.hovered
    readonly property bool ticking: browser.multiple && !ancestor && file.matches === true && (hovered || chosenHere)
    signal picked()

    function tap(modifiers: int, x: real): void {
        forceActiveFocus()
        if (ticking && x < Tokens.small + Tokens.pickerLead)
            browser.toggle(index)
        else if (picks && !(modifiers & (Qt.ControlModifier | Qt.ShiftModifier)))
            picked()
        else if (ancestor)
            browser.goTo(file.kind === "folder" ? file.path : browser.folder)
        else
            browser.choose(index, modifiers)
    }

    height: compact ? Tokens.pickerColumnRow : Tokens.pickerRow
    opacity: file.matches ? 1 : Tokens.disabledAlpha

    ChoiceTint {
        anchors.fill: parent
        chosen: line.chosenHere
        hovered: line.hovered
        cursor: !line.ancestor && line.browser.cursor === line.index
    }

    Row {
        id: cells
        x: Tokens.small
        width: line.width - 2 * Tokens.small
        height: line.height
        spacing: Tokens.control

        Item {
            id: nameCell
            width: line.compact ? cells.width - (chevron.visible ? Tokens.iconSize + cells.spacing : 0)
                                : line.widths[0] ?? cells.width
            height: line.height

            FilePicture {
                anchors.verticalCenter: parent.verticalCenter
                file: line.file
                visible: !line.ticking
            }
            RoundCheck {
                anchors.verticalCenter: parent.verticalCenter
                width: Tokens.pickerTick
                height: Tokens.pickerTick
                visible: line.ticking
                chosen: line.chosenHere
            }
            Txt {
                x: Tokens.pickerLead + Tokens.iconGap
                width: nameCell.width - x
                anchors.verticalCenter: parent.verticalCenter
                visible: line.browser.renaming !== line.file.path
                text: line.file.name ?? ""
                elide: Text.ElideMiddle
            }
            Field {
                x: Tokens.pickerLead + Tokens.iconGap
                width: nameCell.width - x
                anchors.verticalCenter: parent.verticalCenter
                kind: "inline"
                visible: line.browser.renaming === line.file.path
                onVisibleChanged: if (visible) begin()
                onAccepted: line.browser.rename(line.file.path, text)
                onKeyPressed: event => {
                    if (event.key === Qt.Key_Escape) {
                        line.browser.renaming = ""
                        event.accepted = true
                    }
                }
                function begin(): void {
                    setText(line.file.name)
                    focusField()
                    if (line.file.kind === "folder")
                        selectAll()
                    else
                        selectStem()
                }
            }
        }
        Txt {
            width: line.widths[1] ?? 0
            visible: !line.compact && line.widths.length > 1
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            num: true
            elide: Text.ElideRight
            text: Format.modified(line.file.modified)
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
            visible: line.compact && line.file.kind === "folder"
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.iconSize
            text: Tokens.glyphNext
            font.pixelSize: Tokens.iconSize
            opacity: Tokens.quietAlpha
        }
    }

    HoverHandler { id: hover }
    TapHandler {
        id: leftTap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.LeftButton
        onTapped: (point, button) => line.tap(leftTap.point.modifiers, point.position.x)
        onDoubleTapped: {
            if (!line.picks && !line.ancestor)
                line.browser.open(line.index)
            else if (line.picks && line.file.kind !== "folder" && line.file.matches)
                line.browser.activated(line.file.path)
        }
    }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.RightButton
        enabled: !line.ancestor
        onTapped: (point, button) => {
            if (!line.chosenHere)
                line.browser.choose(line.index, Qt.NoModifier)
            line.browser.menu.popup(line, point.position.x, point.position.y, line.browser.fileMenu.choicesFor(line.file), "")
        }
    }
}
