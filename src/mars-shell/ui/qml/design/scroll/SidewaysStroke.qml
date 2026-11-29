pragma ComponentBehavior: Bound
import QtQuick

MouseArea {
    id: stroke

    required property Item over
    readonly property bool holding: way === "sideways"
    signal began()
    signal moved(real dx)
    signal ended(real speed)

    readonly property int speedMs: 80
    readonly property int stillMs: 60
    readonly property int letGoMs: 200
    readonly property int shownBehindMs: 8
    readonly property real shortestSpan: 0.005

    property string way: ""
    property real travelled: 0
    property real travelledAt: 0
    property real priorTravelled: 0
    property real priorAt: 0
    property real shownTravel: 0
    property var samples: []

    acceptedButtons: Qt.NoButton
    onEnabledChanged: if (!enabled) forgetStroke()

    function scrollsSidewaysAt(place: point): bool {
        let item = over
        let local = over.mapFromItem(stroke, place)
        for (let child = item.childAt(local.x, local.y); child; child = item.childAt(local.x, local.y)) {
            local = child.mapFromItem(item, local)
            item = child
            const strip = item as Flickable
            if (strip && strip.flickableDirection !== Flickable.VerticalFlick && strip.contentWidth > strip.width)
                return true
        }
        return false
    }

    function hold(): void {
        travelledAt = priorAt = Clock.monotonic()
        began()
    }

    function follow(dx: real): void {
        const now = Clock.monotonic()
        priorTravelled = travelled
        priorAt = travelledAt
        travelled += dx
        travelledAt = now
        samples = samples.filter(sample => now - sample[0] < speedMs / 1000).concat([[now, travelled]])
    }

    function travelAt(time: real): real {
        if (time >= travelledAt || travelledAt <= priorAt)
            return travelled
        if (time <= priorAt)
            return priorTravelled
        return priorTravelled + (travelled - priorTravelled) * (time - priorAt) / (travelledAt - priorAt)
    }

    function showFingers(): void {
        const shown = travelAt(Clock.monotonic() - shownBehindMs / 1000)
        const step = shown - shownTravel
        if (step === 0)
            return
        shownTravel = shown
        moved(step)
    }

    function fingerSpeed(): real {
        if (samples.length < 2)
            return 0
        const first = samples[0], last = samples[samples.length - 1]
        if (last[0] - first[0] <= shortestSpan || Clock.monotonic() - last[0] >= stillMs / 1000)
            return 0
        return (last[1] - first[1]) / (last[0] - first[0])
    }

    function forgetStroke(): void {
        silence.stop()
        way = ""
        samples = []
        travelled = priorTravelled = shownTravel = 0
    }

    function strokeEnded(): void {
        const wasHolding = holding
        const speed = fingerSpeed()
        forgetStroke()
        if (wasHolding)
            ended(speed)
    }

    function wheeled(pixels: point, phase: int, place: point): bool {
        if (phase === Qt.NoScrollPhase)
            return false
        silence.restart()
        if (phase === Qt.ScrollEnd) {
            strokeEnded()
            return false
        }
        if (way === "" && (pixels.x !== 0 || pixels.y !== 0)) {
            way = Math.abs(pixels.x) > Math.abs(pixels.y) && !scrollsSidewaysAt(place) ? "sideways" : "other"
            if (holding)
                hold()
        }
        if (!holding)
            return false
        follow(pixels.x)
        return true
    }

    onWheel: event => event.accepted = stroke.wheeled(event.pixelDelta, event.phase, Qt.point(event.x, event.y))

    Timer { id: silence; interval: stroke.letGoMs; onTriggered: stroke.strokeEnded() }
    FrameTicker { running: stroke.holding; onTick: stroke.showFingers() }
}
