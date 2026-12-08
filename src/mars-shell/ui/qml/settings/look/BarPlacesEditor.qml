pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: placesEditor

    required property var bar
    required property var run
    readonly property var places: bar.places ?? ({})
    readonly property string connector: Screen.name
    readonly property real screenAspect: Screen.width / Screen.height
    readonly property BarStandIns standIns: BarStandIns {}
    readonly property BarItems items: BarItems {
        locked: false
        connector: placesEditor.connector
        ends: placesEditor.layout.ends
    }
    readonly property Item stage: barStage
    readonly property BarLayout layout: barPlaces.layout
    readonly property real least: layout.implicitWidth
    readonly property real roomiest: band.width / Tokens.barPreviewLeastFit
    readonly property real barWidth: Math.max(least, Math.min(Screen.width, roomiest))
    readonly property real fitNow: band.width > 0 ? Math.min(1, band.width / barWidth) : 1
    property real fit: 1
    Binding on fit {
        when: placesEditor.carriedId === ""
        value: placesEditor.fitNow
        restoreMode: Binding.RestoreNone
    }
    readonly property real stageWidth: band.width / fit
    readonly property var boxes: layout.slots
    readonly property var centres: {
        const found = {}
        for (const id in boxes)
            found[id] = boxes[id].x + boxes[id].width / 2
        return found
    }

    property string carriedId
    property real carriedX: 0
    property real aimedCentre: 0
    property bool aimed: false
    property var liftedFrom: null
    property string pressedId
    property string landingId
    property var expected: null
    property int asking: 0
    property string refused

    readonly property var stripHints: ({
        left: "Workspaces at the left: everything else comes together at the right.",
        middle: "Workspaces in the middle: the other items sit either side.",
        right: "Workspaces at the right: everything else comes together at the left."
    })
    readonly property string hint: carriedId === "" ? "Drag anything on the bar to move it."
        : carriedId === "notifications" ? "The Mars logo stays at an end of the bar."
        : carriedId === "workspaces" ? stripHints[bar.workspaces] ?? ""
        : bar.workspaces === "middle" ? "Any order. Across the workspaces changes its side."
        : "Any order."

    function boxOf(id: string): var {
        return boxes[id] ?? Qt.rect(0, 0, 0, 0)
    }
    function ask(change: var): void {
        const from = expected ?? bar
        const text = JSON.stringify(change)
        if (!moves.differs(change, from) || text === refused)
            return
        refused = ""
        expected = Object.assign({ workspaces: from.workspaces, logo: from.logo, items: from.items }, change)
        asking++
        run("bar.set", change, ok => {
            if (!ok)
                placesEditor.refused = text
            placesEditor.asking--
            if (placesEditor.asking === 0)
                placesEditor.expected = null
        })
    }
    function recarry(): void {
        if (aimed)
            carry(aimedCentre)
    }

    function lift(id: string): void {
        carriedId = id
        aimed = false
        refused = ""
        liftedFrom = moves.choiceOf(id, expected ?? bar)
    }
    function carry(centre: real): void {
        if (carriedId === "")
            return
        const width = boxOf(carriedId).width
        aimedCentre = centre
        aimed = true
        carriedX = moves.held(centre - width / 2, moves.limits(carriedId, bar, boxes, stageWidth), Tokens.barHeight)
        layout.hold(carriedId, carriedX)
        ask(moves.changeAt(carriedId, carriedX, width, bar, centres, stageWidth))
    }
    function drop(): void {
        const speed = pointer.carrying ? pointer.speed().x : 0
        pointer.release()
        pressedId = ""
        if (carriedId === "")
            return
        landingId = carriedId
        layout.letGo(carriedId, speed)
        aimed = false
        liftedFrom = null
        carriedId = ""
    }
    function cancel(): void {
        if (liftedFrom)
            ask(liftedFrom)
        drop()
    }
    function step(id: string, way: int): void {
        ask(moves.stepped(id, way, expected ?? bar))
    }

    function grab(id: string, x: real, from: real): void {
        pressedId = id
        pointer.press(Qt.point(x, 0), Qt.point(from, 0))
        placesEditor.forceActiveFocus()
    }
    function pull(x: real): void {
        if (!pointer.move(Qt.point(x, 0)))
            return
        if (carriedId === "")
            lift(pressedId)
        carry(pointer.at.x + boxOf(carriedId).width / 2)
    }

    onBoxesChanged: Qt.callLater(placesEditor.recarry)

    Keys.onEscapePressed: event => {
        event.accepted = carriedId !== ""
        if (event.accepted)
            cancel()
    }

    implicitHeight: hintLine.y + hintLine.height + Tokens.pad

    BarMoves { id: moves }
    Carry { id: pointer }
    Topic { id: wallpaperTopic; name: "wallpaper" }

    RoundedLayer {
        id: band
        x: Tokens.pad
        y: Tokens.pad
        width: placesEditor.width - 2 * Tokens.pad
        height: Math.ceil(Tokens.barHeight * placesEditor.fit * Tokens.barPreviewRows)

        WallpaperPicture {
            id: picture
            x: Math.round((band.width - width) / 2)
            width: Math.max(band.width, Math.round(Screen.width * placesEditor.fit))
            height: Math.round(width / placesEditor.screenAspect)
            wallpaper: wallpaperTopic.data
        }

        PreviewStage {
            id: barStage
            width: placesEditor.stageWidth
            height: band.height / placesEditor.fit
            scale: placesEditor.fit
            transformOrigin: Item.TopLeft
            sharpness: Math.max(1, placesEditor.fit * Shell.devicePixelRatio(placesEditor))
            layer.enabled: placesEditor.fit < 1
            PixelSnap.active: layer.enabled

            BarPlaces {
                id: barPlaces
                width: barStage.width
                places: placesEditor.places
                shape: placesEditor.bar.shape ?? ""
                solid: placesEditor.bar.solid ?? true
                backdrop: picture
                backdropArea: Qt.rect(-picture.x, 0, barPlaces.width * placesEditor.fit, barPlaces.height * placesEditor.fit)
                piece: BarPiece {
                    editor: placesEditor
                }

                LandingSlot {
                    id: slot
                    property rect box
                    x: slotX.value
                    y: Math.round((Tokens.barHeight - height) / 2)
                    width: box.width
                    height: Tokens.barModuleHeight
                    shown: placesEditor.carriedId !== ""
                    onShownChanged: if (shown) slotX.jump(placesEditor.boxOf(placesEditor.carriedId).x)
                    Binding on box {
                        when: placesEditor.carriedId !== ""
                        value: placesEditor.boxOf(placesEditor.carriedId)
                        restoreMode: Binding.RestoreNone
                    }
                    Spring { id: slotX; feel: Feels.track; target: slot.box.x }
                }
            }
        }
    }

    Connections {
        target: placesEditor.layout
        function onSettled(key: string): void {
            if (key === placesEditor.landingId)
                placesEditor.landingId = ""
        }
    }

    Txt {
        id: hintLine
        x: Tokens.pad
        y: band.y + band.height + Tokens.pad
        width: placesEditor.width - 2 * Tokens.pad
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        role: "sub"
        text: placesEditor.hint
    }
}
