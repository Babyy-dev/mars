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
    readonly property int lead: browser.zoomed(Tokens.pickerLead)
    readonly property int tick: browser.zoomed(Tokens.pickerTick)
    readonly property var arriving: file.arriving ?? null
    readonly property bool ticking: browser.ticking && !ancestor && file.matches === true
    signal picked()

    function tap(modifiers: int, x: real, touch: bool): void {
        forceActiveFocus()
        if (ticking && (touch || x < Tokens.small + line.lead))
            browser.toggle(index)
        else if (picks && !(modifiers & (Qt.ControlModifier | Qt.ShiftModifier)))
            picked()
        else if (ancestor)
            browser.goTo(file.kind === "folder" ? file.path : browser.folder)
        else
            browser.choose(index, modifiers)
    }

    height: browser.zoomed(compact ? Tokens.pickerColumnRow : Tokens.pickerRow)
    Accessible.role: Accessible.ListItem
    Accessible.name: line.file.name
    Accessible.description: Format.fileKind(line.file.kind)
    Accessible.selectable: !line.ancestor
    Accessible.selected: line.chosenHere
    opacity: file.matches ? 1 : Tokens.disabledAlpha

    ChoiceTint {
        anchors.fill: parent
        chosen: line.chosenHere
        hovered: line.hovered || rowCarry.hot
        cursor: !line.ancestor && line.browser.cursor === line.index
    }

    Row {
        id: cells
        x: Tokens.small
        width: line.width - 2 * Tokens.small
        height: line.height
        spacing: Tokens.control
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
                visible: line.browser.renaming !== line.file.path
                horizontalAlignment: Text.AlignLeft
                text: line.file.name ?? ""
                elide: Text.ElideMiddle
            }
            Field {
                x: line.lead + Tokens.iconGap
                width: nameCell.width - x
                anchors.verticalCenter: parent.verticalCenter
                kind: "inline"
                visible: line.browser.renaming === line.file.path
                onVisibleChanged: if (visible) begin()
                Component.onCompleted: if (line.browser.renaming === line.file.path) begin()
                onKeyPressed: event => {
                    if (event.key === Qt.Key_Escape)
                        line.browser.renaming = ""
                    else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                        line.browser.rename(line.file.path, text)
                    else
                        return
                    event.accepted = true
                }
                Keys.onPressed: event => event.accepted = true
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

    Loader {
        id: arrivingLine
        active: line.arriving !== null
        x: cells.x + nameText.x
        y: (line.height + nameText.height) / 2
        width: Math.min(nameText.width, Tokens.arrivingLineMost)
        sourceComponent: ProgressLine {
            width: arrivingLine.width
            progress: line.arriving?.fraction ?? 0
        }
    }

    FileCarry {
        id: rowCarry
        anchors.fill: parent
        browser: line.browser
        file: line.ancestor ? null : line.file
        into: line.file.kind === "folder" && !line.browser.inArchive ? line.file.path : ""
    }
    HoverHandler { id: hover }
    TapHandler {
        id: leftTap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.LeftButton
        onTapped: (point, button) => {
            line.tap(leftTap.point.modifiers, point.position.x, point.device.type === PointerDevice.TouchScreen)
            if (line.arriving)
                line.browser.progressAsked(arrivingLine, line.arriving.job, "")
        }
        onLongPressed: {
            if (leftTap.point.device.type === PointerDevice.TouchScreen && !line.ancestor && line.browser.multiple)
                line.browser.toggle(line.index)
        }
        onDoubleTapped: {
            if (!line.picks && !line.ancestor)
                line.browser.open(line.index)
            else if (line.picks && !line.browser.opensAsFolder(line.file) && line.file.matches)
                line.browser.activated(line.file.path)
        }
    }
    NewWindowTap {
        browser: line.browser
        folder: line.browser.opensInNewWindow(line.file) ? line.file.path : ""
    }
    SecondaryTap {
        enabled: !line.ancestor
        holds: !line.browser.multiple
        onAsked: (x, y) => line.browser.showMenu(line.index, line.file, line, x, y)
    }
}
