pragma ComponentBehavior: Bound
import QtQuick

DepthPose {
    id: parallax

    enum Motion { Resting, Nudge, Swipe, SteppedBack, Settle }

    readonly property real reach: 0.015
    readonly property real nudgeSeconds: 1.0
    readonly property real nudgeSize: 0.6
    readonly property real settleSeconds: 1.2
    readonly property real nudgePeakAt: 1 / 3
    readonly property real inPlacePx: 0.5
    readonly property real inPlaceReach: inPlacePx / (reach * width)
    readonly property real inPlaceGrowth: 2 * inPlacePx / (stepBackGrowth * width)

    offset: Qt.vector2d(across.value * reach, 0)
    back: forward.value

    property int motion: Parallax.Resting
    property bool fingersOn: false
    property real pathAt: 0
    property int nudgeSide: 0
    property real settleDepth: 0

    function travelled(direction: int): void {
        if (!moves || motion === Parallax.Swipe || motion === Parallax.SteppedBack || motion === Parallax.Settle)
            return
        nudgeSide = -direction
        trace(Parallax.Nudge)
    }

    function follow(direction: int, progress: real): void {
        if (!moves)
            return
        motion = Parallax.Swipe
        fingersOn = true
        tracer.running = false
        across.feel = Feels.track
        forward.feel = Feels.track
        const againstTravel = -direction
        across.target = againstTravel * progress
        forward.target = 0
    }

    function letGo(): void {
        if (!fingersOn)
            return
        fingersOn = false
        across.feel = Feels.slide
        forward.feel = Feels.slide
        across.target = 0
        forward.target = 0
        restWhenStill()
    }

    function stepBack(depth: real): void {
        if (!moves || depth <= 0) {
            rest()
            return
        }
        fingersOn = false
        tracer.running = false
        across.jump(0)
        forward.jump(depth)
        motion = Parallax.SteppedBack
    }

    function settle(): void {
        if (motion !== Parallax.SteppedBack)
            return
        settleDepth = forward.value
        trace(Parallax.Settle)
    }

    function trace(path: int): void {
        motion = path
        across.feel = Feels.track
        forward.feel = Feels.track
        pathAt = 0
        tracer.running = true
    }

    function nudgedBy(at: real): real {
        return Math.pow(at / nudgePeakAt, 2) * Math.pow((1 - at) / (1 - nudgePeakAt), 4)
    }

    function settledFrom(at: real): real {
        return Math.pow(1 - at, 3) * (1 + 3 * at)
    }

    function pointOnPath(at: real): vector2d {
        if (motion === Parallax.Nudge)
            return Qt.vector2d(nudgeSide * nudgeSize * nudgedBy(at), 0)
        return Qt.vector2d(0, settleDepth * settledFrom(at))
    }

    function advancePath(dt: real): void {
        const seconds = motion === Parallax.Nudge ? nudgeSeconds : settleSeconds
        pathAt = Math.min(1, pathAt + dt / seconds)
        if (pathAt === 1) {
            tracer.running = false
            across.target = 0
            forward.target = 0
            restWhenStill()
            return
        }
        const point = pointOnPath(pathAt)
        across.target = point.x
        forward.target = point.y
    }

    function restWhenStill(): void {
        if (fingersOn || tracer.running || across.running || forward.running)
            return
        motion = Parallax.Resting
    }

    function rest(): void {
        fingersOn = false
        tracer.running = false
        across.jump(0)
        forward.jump(0)
        motion = Parallax.Resting
    }

    onMovesChanged: if (!moves) rest()

    Spring { id: across; target: 0; precision: parallax.inPlaceReach; onSettled: parallax.restWhenStill() }
    Spring { id: forward; target: 0; precision: parallax.inPlaceGrowth; onSettled: parallax.restWhenStill() }
    FrameTicker { id: tracer; onTick: dt => parallax.advancePath(dt) }
}
