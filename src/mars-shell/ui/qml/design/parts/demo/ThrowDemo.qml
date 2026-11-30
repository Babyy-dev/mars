pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: demo

    required property real carry

    readonly property bool playing: OnScreen.shown
    readonly property rect area: Qt.rect(Tokens.demoGapsOut, Tokens.demoBarHeight + Tokens.demoGapsOut,
        Tokens.demoWidth - 2 * Tokens.demoGapsOut, Tokens.demoHeight - Tokens.demoBarHeight - 2 * Tokens.demoGapsOut)
    readonly property real widthShare: 0.36
    readonly property real heightShare: 0.42
    readonly property size windowSize: Qt.size(Math.round(area.width * widthShare), Math.round(area.height * heightShare))
    readonly property point grabShare: Qt.point(0.5, 0.3)
    readonly property real handSeconds: 0.24
    readonly property real followPx: 14
    readonly property var flings: [
        [[0.75, 0.45], [0, 0.55]],
        [[0.15, 0.9], [1, 0]],
        [[0.5, 1], [0.5, 0]],
        [[0.2, 0.2], [1, 0.7]]
    ]
    readonly property var beats: [
        { wait: 450, act: () => demo.pointing = true },
        { wait: 420, act: () => demo.held = true },
        { wait: 300, act: () => demo.letGo() },
        { wait: 350, act: () => demo.pointing = false },
        { wait: 1500, act: () => demo.fadeTo((demo.throwIndex + 1) % demo.flings.length) }
    ]

    property int throwIndex: 0
    property int beat: 0
    property bool ending: false
    property bool pointing: false
    property bool held: false
    property point rest
    property point pointerAt

    implicitHeight: stage.height

    function spot(share: var): point {
        return Qt.point(area.x + share[0] * (area.width - windowSize.width), area.y + share[1] * (area.height - windowSize.height))
    }
    function grabbed(at: point): point {
        return Qt.point(at.x + windowSize.width * grabShare.x, at.y + windowSize.height * grabShare.y)
    }
    function begin(): void {
        ending = false
        beat = 0
        pointing = false
        held = false
        rest = spot(flings[throwIndex][0])
        pointerAt = grabbed(rest)
        scenery.active = false
        scenery.active = true
        veil.target = 1
        schedule()
    }
    function schedule(): void {
        clock.interval = ending ? Tokens.demoVeilMs : beats[beat].wait
        clock.restart()
    }
    function advance(): void {
        if (ending) {
            begin()
            return
        }
        const now = beats[beat]
        beat += 1
        now.act()
        schedule()
    }
    function fadeTo(index: int): void {
        throwIndex = index
        ending = true
        veil.target = 0
    }
    function letGo(): void {
        const from = spot(flings[throwIndex][0])
        const mark = spot(flings[throwIndex][1])
        const speed = Qt.point((mark.x - from.x) / handSeconds, (mark.y - from.y) / handSeconds)
        const travel = Math.hypot(mark.x - from.x, mark.y - from.y)
        const landing = hand.rest(Qt.rect(from.x, from.y, windowSize.width, windowSize.height), speed, area)
        const thrown = scenery.item as DemoWindow
        held = false
        rest = Qt.point(landing.x, landing.y)
        thrown.fling(speed)
        pointerAt = Qt.point(pointerAt.x + (mark.x - from.x) / travel * followPx, pointerAt.y + (mark.y - from.y) / travel * followPx)
    }

    onPlayingChanged: playing ? begin() : clock.stop()
    onCarryChanged: {
        if (!playing || ending)
            return
        fadeTo(throwIndex)
        schedule()
    }
    Component.onCompleted: if (playing) begin()

    Timer { id: clock; onTriggered: demo.advance() }
    Throw { id: hand; carry: demo.carry }
    Spring { id: veil; feel: Feels.fade; target: 1 }

    DemoStage {
        id: stage
        x: Math.max(0, (demo.width - width) / 2)

        DemoBar {
            width: stage.width
            height: Tokens.demoBarHeight
            workspace: 0
            occupied: [0]
        }
        Loader {
            id: scenery
            anchors.fill: parent
            opacity: Math.max(0, veil.value)
            active: false
            sourceComponent: DemoWindow {
                app: "chat"
                place: Qt.rect(demo.rest.x, demo.rest.y, demo.windowSize.width, demo.windowSize.height)
                focused: true
                lifted: true
                held: demo.held
                moveFeel: Tokens.springy(Feels.thrown)
            }
        }
        DemoPointer {
            at: demo.pointerAt
            shown: demo.pointing
            pressed: demo.held
        }
    }
}
