pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: surface

    required property bool dragging
    required property real pointerX
    required property real pointerY
    signal finished()

    readonly property var listed: (devicesTopic.data.devices ?? []).filter(device => device.reachable !== false)
    readonly property var transfers: devicesTopic.data.transfers ?? []
    property list<int> earlier: []
    property string sentTo: ""
    property bool replied: false
    property bool expectsTransfer: false
    readonly property var ours: sentTo === "" ? null : transfers.find(transfer => transfer.key === sentTo && transfer.sending && earlier.indexOf(transfer.id) < 0) ?? null
    readonly property bool ready: listed.length > 0
    readonly property string shownAs: "devices.shelf"
    readonly property var monitor: monitors.list.find(row => row.id === screenName) ?? null
    readonly property bool pointed: monitor !== null && !isNaN(pointerX) && !isNaN(pointerY)

    name: "devices-shelf"
    layer: LayerSurface.Overlay
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    keyboard: LayerSurface.KeyboardNone
    exclusiveZone: -1
    implicitHeight: stage.cardTop + stage.fullHeight + Tokens.shadowRoom[2]

    function arrive(): void {
        if (!dragging || !ready || stage.live)
            return
        shown = true
        const span = Shell.iconSpan(screenName, "devices")
        stage.iconLeft = span.left ?? 0
        stage.iconWidth = span.width ?? 0
        stage.iconAtEnd = span.end
        sentTo = ""
        replied = false
        stage.enter()
    }
    function send(key: string, drop: DragEvent): void {
        const args = dropped.sendArgs(key, drop)
        drop.acceptProposedAction()
        earlier = transfers.map(transfer => transfer.id)
        expectsTransfer = dropped.makeTransfer(drop)
        sentTo = key
        stage.send(key)
        Core.call("link.send", args, (ok, reply) => {
            Core.logged("devices-shelf: send")(ok, reply)
            if (!ok)
                stage.leave()
            surface.replied = ok
        })
    }

    function letGo(): void {
        if (dragging || stage.holdsDrag)
            return
        if (stage.live)
            stage.leave()
        else if (stage.phase === "gone")
            finished()
    }

    onDraggingChanged: dragging ? arrive() : letGo()
    onReadyChanged: arrive()
    Component.onCompleted: {
        setInputItems([stage.shape])
        Shell.setShown(surface.shownAs, true)
        arrive()
    }
    Component.onDestruction: Shell.setShown(surface.shownAs, false)

    Topic { id: devicesTopic; name: "link.devices" }
    DroppedThings { id: dropped }
    Topic { id: monitors; name: "hypr.monitors" }

    DropShelf {
        id: stage
        width: surface.width
        height: surface.height
        devices: surface.listed
        pointed: surface.pointed
        pointer: surface.pointed ? Qt.point(surface.pointerX - surface.monitor.x, surface.pointerY - surface.monitor.y) : Qt.point(0, 0)
        progress: surface.ours ? surface.ours.done / Math.max(1, surface.ours.total) : 0
        finished: surface.replied && (surface.expectsTransfer ? surface.ours !== null && surface.ours.state === "done" : true)
        onChosen: (key, drop) => surface.send(key, drop)
        onHoldsDragChanged: surface.letGo()
        onSettled: stage.leave()
        onGone: {
            surface.shown = false
            surface.finished()
        }
    }
}
