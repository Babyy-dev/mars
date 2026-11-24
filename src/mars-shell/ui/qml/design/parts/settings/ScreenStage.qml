pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: stage

    required property var things
    required property var wallpaper
    required property string picked
    property var devices: []
    property string hint
    signal chose(string id)
    signal placed(string id, point at, var settled)
    signal madeMain(string id)

    readonly property var arranged: things.filter(thing => thing.use === "main" || thing.use === "extend")
    readonly property var main: things.find(thing => thing.use === "main") ?? null
    readonly property var inPicture: arranged.concat(devices)
    readonly property int lit: things.filter(thing => thing.use !== "off").length + devices.length
    readonly property bool screensSeveral: arranged.length > 1
    readonly property bool several: inPicture.length > 1
    readonly property real leftmost: inPicture.reduce((least, thing) => Math.min(least, thing.x), Infinity)
    readonly property real topmost: inPicture.reduce((least, thing) => Math.min(least, thing.y), Infinity)
    readonly property real spanX: inPicture.reduce((most, thing) => Math.max(most, thing.x + thing.width), -Infinity) - leftmost
    readonly property real spanY: inPicture.reduce((most, thing) => Math.max(most, thing.y + thing.height), -Infinity) - topmost
    readonly property real widest: inPicture.reduce((most, thing) => Math.max(most, thing.width), 0)
    readonly property real tallest: inPicture.reduce((most, thing) => Math.max(most, thing.height), 0)
    readonly property real roomBelow: several ? hintLine.height + Tokens.arrangementHintBelow + Tokens.arrangementPad : Tokens.arrangementPad
    readonly property real roomWidth: width - 2 * Tokens.arrangementSide
    readonly property real roomHeight: height - Tokens.arrangementPad - roomBelow
    readonly property bool laidOut: arranged.length > 0 && width > 0
    readonly property real air: several ? Tokens.arrangementAir : 0
    readonly property real fit: laidOut ? Math.min(roomWidth / (spanX + air * widest),
                                                    roomHeight / (spanY + air * tallest), Tokens.arrangementFitMost) : 0
    readonly property real originX: laidOut ? (width - spanX * fit) / 2 - leftmost * fit : 0
    readonly property real originY: laidOut ? Tokens.arrangementPad + (roomHeight - spanY * fit) / 2 - topmost * fit : 0

    property string carriedId
    property string barFrom
    property string aimed
    property var mainSpot: null
    property var spotsById: ({})
    property bool ready: false
    readonly property var carriedThing: things.find(thing => thing.id === carriedId) ?? devices.find(device => device.id === carriedId) ?? null
    readonly property bool carryingDevice: devices.some(device => device.id === carriedId)
    readonly property var riders: carryingDevice ? ridersOf(carriedId) : []
    readonly property var carriedSpot: carriedId !== "" ? spotsById[carriedId] ?? null : null

    function has(id: string): bool {
        return things.some(thing => thing.id === id) || devices.some(device => device.id === id)
    }
    function ridersOf(id: string): var {
        const family = [id]
        let grew = true
        while (grew) {
            grew = false
            for (const device of devices) {
                if (family.includes(device.id) || device.beside?.kind !== "device" || !family.includes(device.beside.id))
                    continue
                family.push(device.id)
                grew = true
            }
        }
        return family.slice(1)
    }
    function box(thing: var): rect {
        return Qt.rect(thing.x, thing.y, thing.width, thing.height)
    }
    function drawn(x: real, y: real, thing: var): rect {
        const half = Tokens.arrangementTileGap / 2
        return Qt.rect(Math.round(originX + x * fit) + half, Math.round(originY + y * fit) + half,
                       Math.round(thing.width * fit) - 2 * half, Math.round(thing.height * fit) - 2 * half)
    }
    function shown(thing: var): rect {
        if (thing.use !== "mirror" || main === null)
            return drawn(thing.x, thing.y, thing)
        const under = drawn(main.x, main.y, main)
        return Qt.rect(under.x + Tokens.mirrorOffset, under.y + Tokens.mirrorOffset, under.width, under.height)
    }
    function logical(at: point): point {
        const half = Tokens.arrangementTileGap / 2
        return Qt.point((at.x - half - originX) / fit, (at.y - half - originY) / fit)
    }
    function extendedAt(at: point): string {
        const under = things.find(thing => {
            const place = shown(thing)
            return thing.use === "extend" && at.x >= place.x && at.x <= place.x + place.width && at.y >= place.y && at.y <= place.y + place.height
        })
        return under ? under.id : ""
    }
    function sync(): void {
        for (let i = order.count - 1; i >= 0; --i)
            if (!has(order.get(i).thingId))
                order.remove(i)
        things.concat(devices).forEach((thing, i) => {
            let at = -1
            for (let j = i; j < order.count && at < 0; ++j)
                if (order.get(j).thingId === thing.id)
                    at = j
            if (at < 0)
                order.insert(i, { thingId: thing.id })
            else if (at !== i)
                order.move(at, i, 1)
        })
        if (carriedId !== "" && !has(carriedId)) {
            carry.release()
            carriedId = ""
        }
        if (barCarry.pressed && !has(barFrom))
            barCarry.release()
        if (aimed !== "" && !has(aimed))
            aimed = ""
        ready = ready || things.length > 0
    }
    onDevicesChanged: sync()
    function jumpAll(): void {
        if (carry.carrying)
            return
        for (const id in spotsById)
            spotsById[id].jumpToPlace()
    }
    function sendGhostHome(target: string): void {
        const spot = spotsById[target !== "" ? target : barFrom]
        ghostHoming = spot !== undefined
        if (!spot)
            return
        ghostX.target = spot.drawnX + spot.drawnWidth / 2
        ghostY.target = spot.drawnY + Math.max(Tokens.barStripLeast, spot.drawnHeight * Tokens.barHeight / spot.thing.height) / 2
    }
    property bool ghostHoming: false

    onThingsChanged: sync()
    onWidthChanged: jumpAll()
    onHeightChanged: jumpAll()
    Component.onCompleted: sync()

    ListModel { id: order }
    Carry { id: carry }
    Carry { id: barCarry }
    Snap {
        id: snap
        size: stage.carriedThing ? Qt.size(stage.carriedThing.width, stage.carriedThing.height) : Qt.size(0, 0)
        others: {
            if (!stage.carriedThing)
                return []
            const screens = stage.arranged.filter(thing => thing.id !== stage.carriedId)
            const devices = stage.carryingDevice ? stage.devices.filter(device => device.id !== stage.carriedId && !stage.riders.includes(device.id)) : []
            return screens.concat(devices).map(thing => stage.box(thing))
        }
    }

    Item {
        anchors.fill: parent
        clip: true

        Txt {
            id: hintLine
            visible: stage.several && stage.hint !== ""
            x: Tokens.arrangementSide
            width: stage.width - 2 * Tokens.arrangementSide
            y: stage.height - height - Tokens.arrangementHintBelow
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            role: "caption"
            text: stage.hint
        }

        LandingSlot {
            id: slot
            readonly property rect place: stage.carriedThing ? stage.drawn(snap.landing.x, snap.landing.y, stage.carriedThing) : Qt.rect(0, 0, 0, 0)
            x: slotX.value
            y: slotY.value
            width: place.width
            height: place.height
            shown: carry.carrying
            Spring { id: slotX; feel: Feels.track; target: slot.place.x }
            Spring { id: slotY; feel: Feels.track; target: slot.place.y }
        }

        Repeater {
            id: spots
            model: order
            Item {
                id: spot

                required property string thingId
                readonly property var device: stage.devices.find(entry => entry.id === thingId) ?? null
                readonly property bool isDevice: device !== null
                readonly property var thing: device ?? stage.things.find(entry => entry.id === thingId) ?? ({ use: "off", x: 0, y: 0, width: 1, height: 1, label: "" })
                readonly property bool isLit: isDevice || thing.use !== "off"
                readonly property bool isMain: !isDevice && thing.use === "main"
                readonly property bool movable: isDevice || (stage.screensSeveral && (isMain || thing.use === "extend"))
                readonly property bool held: stage.carriedId === thingId && carry.carrying
                readonly property bool moving: held || thrown || landed
                readonly property bool rides: isDevice && stage.riders.includes(thingId) && stage.carriedSpot !== null && stage.carriedSpot.moving
                readonly property real rideX: rides ? stage.carriedSpot.drawnX + stage.shown(thing).x - stage.shown(stage.carriedThing).x : 0
                readonly property real rideY: rides ? stage.carriedSpot.drawnY + stage.shown(thing).y - stage.shown(stage.carriedThing).y : 0
                readonly property bool follows: !isDevice && thing.use === "mirror" && stage.mainSpot !== null && stage.mainSpot !== spot
                property bool landed: false
                property point landing
                property bool thrown: false
                property bool placedOnce: false
                readonly property rect place: landed ? stage.drawn(landing.x, landing.y, thing) : stage.shown(thing)
                readonly property real drawnX: follows ? stage.mainSpot.drawnX + Tokens.mirrorOffset : px.value
                readonly property real drawnY: follows ? stage.mainSpot.drawnY + Tokens.mirrorOffset : py.value
                readonly property real drawnWidth: follows ? stage.mainSpot.drawnWidth : pw.value
                readonly property real drawnHeight: follows ? stage.mainSpot.drawnHeight : ph.value

                function jumpToPlace(): void {
                    placedOnce = place.width > 0
                    px.jump(place.x)
                    py.jump(place.y)
                    pw.jump(place.width)
                    ph.jump(place.height)
                }
                function letGo(): void {
                    const carried = carry.carrying
                    const speed = carry.speed()
                    const at = snap.landing
                    carry.release()
                    if (!carried)
                        return
                    thrown = true
                    if (at.x !== thing.x || at.y !== thing.y) {
                        landing = at
                        landed = true
                        stage.placed(thing.id, at, () => spot.landed = false)
                    }
                    px.speed = speed.x
                    py.speed = speed.y
                }
                function restIfStill(): void {
                    if (!px.running && !py.running)
                        thrown = false
                }

                x: place.x
                y: place.y
                width: place.width
                height: place.height
                z: held || thrown ? 3 : rides && (stage.carriedSpot.held || stage.carriedSpot.thrown) ? 2 : thing.use === "mirror" ? 0 : 1
                transform: [
                    Scale {
                        xScale: spot.place.width > 0 ? spot.drawnWidth / spot.place.width : 1
                        yScale: spot.place.height > 0 ? spot.drawnHeight / spot.place.height : 1
                    },
                    Translate {
                        x: spot.drawnX - spot.place.x
                        y: spot.drawnY - spot.place.y
                    }
                ]

                Spring { id: px; feel: spot.thrown ? Tokens.springy(Feels.arrive) : Feels.glide; target: spot.held ? carry.at.x : spot.rides ? spot.rideX : spot.place.x; onSettled: spot.restIfStill() }
                Spring { id: py; feel: spot.thrown ? Tokens.springy(Feels.arrive) : Feels.glide; target: spot.held ? carry.at.y : spot.rides ? spot.rideY : spot.place.y; onSettled: spot.restIfStill() }
                Spring { id: pw; feel: Feels.glide; target: spot.place.width }
                Spring { id: ph; feel: Feels.glide; target: spot.place.height }

                Component.onCompleted: {
                    stage.spotsById[thingId] = spot
                    jumpToPlace()
                    if (isMain)
                        stage.mainSpot = spot
                    if (stage.ready && isLit)
                        tile.arrive()
                }
                Component.onDestruction: {
                    if (stage.spotsById[thingId] === spot)
                        delete stage.spotsById[thingId]
                    if (stage.mainSpot === spot)
                        stage.mainSpot = null
                }
                onPlaceChanged: if (!placedOnce) jumpToPlace()
                onIsLitChanged: if (isLit) jumpToPlace()
                onIsMainChanged: if (isMain) stage.mainSpot = spot
                onRideXChanged: if (rides) px.jump(rideX)
                onRideYChanged: if (rides) py.jump(rideY)
                onFollowsChanged: {
                    if (follows)
                        return
                    px.jump(drawnX)
                    py.jump(drawnY)
                    pw.jump(drawnWidth)
                    ph.jump(drawnHeight)
                }

                Connections {
                    target: carry
                    enabled: spot.held
                    function onAtChanged(): void {
                        px.jump(carry.at.x)
                        py.jump(carry.at.y)
                    }
                }

                ScreenTile {
                    id: tile
                    anchors.fill: parent
                    wallpaper: stage.wallpaper
                    aspect: spot.thing.width / spot.thing.height
                    name: spot.thing.use === "mirror" ? "" : spot.thing.label
                    barShare: spot.isMain ? Tokens.barHeight / spot.thing.height : 0
                    chosen: stage.lit > 1 && stage.picked === spot.thingId
                    aimed: stage.aimed === spot.thingId
                    lifted: spot.held || spot.rides && stage.carriedSpot.held
                    dimmed: spot.thing.use === "mirror"
                    shown: spot.isLit
                    device: spot.isDevice
                    screen: spot.isDevice ? spot.thing.screen ?? null : null
                    face: spot.isDevice ? spot.thing.face ?? null : null
                }

                MouseArea {
                    anchors.fill: parent
                    enabled: spot.isLit
                    preventStealing: true
                    cursorShape: enabled ? Qt.PointingHandCursor : undefined
                    onPressed: mouse => {
                        stage.chose(spot.thingId)
                        if (!spot.movable)
                            return
                        stage.carriedId = spot.thingId
                        spot.thrown = false
                        carry.press(mapToItem(stage, mouse.x, mouse.y), Qt.point(spot.drawnX, spot.drawnY))
                    }
                    onPositionChanged: mouse => {
                        if (stage.carriedId !== spot.thingId)
                            return
                        const pointer = mapToItem(stage, mouse.x, mouse.y)
                        if (!carry.pressed || !carry.move(pointer))
                            return
                        snap.held = stage.logical(carry.at)
                        if (!slot.visible) {
                            slotX.jump(slotX.target)
                            slotY.jump(slotY.target)
                        }
                    }
                    onReleased: if (stage.carriedId === spot.thingId) spot.letGo()
                    onCanceled: if (stage.carriedId === spot.thingId) spot.letGo()
                }

                MouseArea {
                    width: parent.width
                    height: Tokens.barStripGrab
                    enabled: spot.isMain && stage.screensSeveral
                    preventStealing: true
                    cursorShape: enabled ? Qt.PointingHandCursor : undefined
                    onPressed: mouse => {
                        const at = mapToItem(stage, mouse.x, mouse.y)
                        stage.barFrom = spot.thingId
                        stage.ghostHoming = false
                        barCarry.press(at, at)
                        ghostX.jump(at.x)
                        ghostY.jump(at.y)
                    }
                    onPositionChanged: mouse => {
                        if (!barCarry.move(mapToItem(stage, mouse.x, mouse.y)))
                            return
                        ghostX.jump(barCarry.at.x)
                        ghostY.jump(barCarry.at.y)
                        stage.aimed = stage.extendedAt(barCarry.at)
                    }
                    onReleased: {
                        const carried = barCarry.carrying
                        const target = stage.aimed
                        barCarry.release()
                        stage.aimed = ""
                        if (!carried)
                            return
                        stage.sendGhostHome(target)
                        if (target !== "")
                            stage.madeMain(target)
                    }
                    onCanceled: {
                        barCarry.release()
                        stage.aimed = ""
                        stage.sendGhostHome("")
                    }
                }
            }
        }

        BarStrip {
            id: ghost
            x: ghostX.value - width / 2
            y: ghostY.value - height / 2
            z: 4
            width: Tokens.barGhostWidth
            height: Tokens.barGhostHeight
            lifted: true
            opacity: Math.max(0, ghostFade.value)
            visible: opacity > 0.01
            Spring {
                id: ghostX
                feel: Feels.page
                onSettled: if (!ghostY.running) stage.ghostHoming = false
            }
            Spring {
                id: ghostY
                feel: Feels.page
                onSettled: if (!ghostX.running) stage.ghostHoming = false
            }
            Spring { id: ghostFade; feel: Feels.fade; target: barCarry.carrying || stage.ghostHoming ? 1 : 0 }
        }
    }
}
