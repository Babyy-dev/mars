pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: pinches

    required property Overview overview
    required property OverviewStage stage
    property int heardSerial: -1
    property int serial: -1
    property int into: 0
    property bool entered: false
    property real grip: 0
    property point offset: Qt.point(0, 0)
    readonly property PinchState state: PinchState {}
    readonly property Topic pinch: Topic { name: "hypr.pinch" }
    readonly property Connections listening: Connections {
        target: pinches.pinch
        function onChanged() { pinches.heard(pinches.pinch.data) }
    }
    readonly property FrameTicker ticker: FrameTicker {
        running: pinches.overview.pinching && pinches.overview.shown
        onTick: pinches.follow()
    }

    function heard(fingers: var): void {
        if (fingers.serial === undefined)
            return
        const snapshot = heardSerial === -1
        if (fingers.serial !== heardSerial) {
            heardSerial = fingers.serial
            if (!snapshot || fingers.down)
                began(fingers.serial, fingers.kind, fingers.monitor)
        }
        if (!fingers.down)
            lifted()
    }

    function began(gesture: int, kind: string, monitor: string): void {
        if (SessionLock.held)
            return
        if (overview.pinching)
            dropStale()
        if (kind === "pinch" && !overview.isOpen)
            pinchIn(gesture, monitor)
        else if (kind === "spread" && overview.interactive)
            spreadOut(gesture)
    }

    function pinchIn(gesture: int, monitor: string): void {
        take(gesture, 1)
        overview.pinching = true
        overview.begin(true, monitor)
    }

    function spreadOut(gesture: int): void {
        take(gesture, 0)
        const current = state.refresh(gesture) === PinchState.Current
        const card = current && overview.pointed ? stage.hit(state.from.x, state.from.y) : null
        into = card ? card.num : overview.selected !== -1 ? overview.selected : overview.model.active
        overview.zoomWs = into
        overview.pinching = true
    }

    function take(gesture: int, heldGrip: real): void {
        serial = gesture
        entered = false
        grip = heldGrip
        offset = Qt.point(0, 0)
        state.attach()
    }

    function dropStale(): void {
        state.refresh(serial)
        land()
    }

    function lifted(): void {
        if (!overview.pinching || overview.shown)
            return
        if (state.refresh(serial) === PinchState.Current && state.phase === PinchState.Closing)
            overview.finish()
    }

    function follow(): void {
        const reading = state.refresh(serial)
        if (reading === PinchState.Waiting)
            return
        if (reading === PinchState.Current)
            show()
        if (reading === PinchState.Replaced || state.settled)
            land()
    }

    function show(): void {
        overview.pinchAt(state.z)
        grip = state.grip
        offset = state.offset(stage.target, Qt.size(stage.width, stage.height), state.z, state.grip)
        if (state.phase === PinchState.SpreadEnter && !entered) {
            entered = true
            overview.enterPinched(into)
        }
    }

    function land(): void {
        switch (state.phase) {
        case PinchState.Opening:
        case PinchState.Open:
        case PinchState.SpreadHeld:
        case PinchState.SpreadReopen:
            overview.leavePinch(grip)
            return
        default:
            overview.finish()
        }
    }
}
