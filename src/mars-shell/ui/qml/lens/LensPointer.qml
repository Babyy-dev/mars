pragma ComponentBehavior: Bound
import QtQuick

MouseArea {
    id: pointer

    required property Lens lens
    required property Choice choice
    required property LensCanvas canvas
    property string gesture: ""
    property point start
    readonly property int pad: 8
    readonly property int smallest: 16
    readonly property int still: 4
    readonly property int pointGap: 3
    readonly property int onWordSlack: 6
    readonly property int nearWordSlack: 40
    readonly property real strokeLetGo: 0.6

    acceptedButtons: Qt.LeftButton
    preventStealing: true
    cursorShape: lens.waitingForWords ? Qt.BusyCursor : lens.mode === "text" ? Qt.IBeamCursor : Qt.CrossCursor

    function textGestureAt(p: point, shift: bool): void {
        const onWord = choice.wordAt(p.x, p.y, onWordSlack)
        const i = onWord >= 0 ? onWord : choice.wordAt(p.x, p.y, nearWordSlack)
        gesture = i >= 0 ? "text" : "none"
        if (i < 0)
            return
        if (shift && choice.picked) {
            choice.focusWord = i
        } else if (choice.picked && i >= choice.first && i <= choice.last && choice.first !== choice.last) {
            const nearerEnd = choice.last - i <= i - choice.first
            choice.anchorWord = nearerEnd ? choice.first : choice.last
            choice.focusWord = nearerEnd ? choice.last : choice.first
        } else {
            choice.boxed = false
            choice.anchorWord = i
            choice.focusWord = i
        }
    }

    function begin(p: point, shift: bool): void {
        const handle = choice.handleAt(p.x, p.y)
        if (handle >= 0) {
            gesture = "text"
            const other = handle === choice.first ? choice.last : choice.first
            choice.anchorWord = other
            choice.focusWord = handle
        } else if (lens.mode === "text" || (choice.picked && choice.wordAt(p.x, p.y, onWordSlack) >= 0)) {
            textGestureAt(p, shift)
        } else {
            gesture = "circle"
            canvas.ink.clear()
            canvas.ink.add(p)
            canvas.inkAmount.jump(1)
        }
    }

    function follow(p: point, moved: real): void {
        if (gesture === "text") {
            if (moved >= still)
                choice.focusWord = choice.wordAt(p.x, p.y, -1)
            return
        }
        if (gesture !== "circle")
            return
        const points = canvas.ink.points
        const last = points[points.length - 1]
        if (Math.hypot(p.x - last.x, p.y - last.y) >= pointGap)
            canvas.ink.add(p)
        canvas.inkAmount.jump(1)
    }

    function finishCircle(): void {
        const points = canvas.ink.points
        const xs = points.map(p => p.x)
        const ys = points.map(p => p.y)
        const x0 = Math.max(Math.min(...xs) - pad, 0)
        const y0 = Math.max(Math.min(...ys) - pad, 0)
        const x1 = Math.min(Math.max(...xs) + pad, lens.shotWidth)
        const y1 = Math.min(Math.max(...ys) + pad, lens.shotHeight)
        if (x1 - x0 - 2 * pad < smallest && y1 - y0 - 2 * pad < smallest) {
            const at = points[points.length - 1]
            canvas.ink.clear()
            canvas.inkAmount.target = 0
            choice.tap(at.x, at.y)
            return
        }
        canvas.inkAmount.jump(Math.min(canvas.inkAmount.value, strokeLetGo))
        canvas.inkAmount.target = 0
        choice.selectRegion(x0, y0, x1 - x0, y1 - y0)
    }

    function finish(moved: real): void {
        const was = gesture
        gesture = ""
        if (was === "text")
            choice.pick(choice.anchorWord, choice.focusWord)
        else if (was === "none" && moved < still && choice.chosen)
            choice.clear()
        else if (was === "circle")
            finishCircle()
    }

    onPressed: mouse => {
        lens.focusCanvas()
        start = Qt.point(mouse.x, mouse.y)
        begin(canvas.toDoc(mouse.x, mouse.y), (mouse.modifiers & Qt.ShiftModifier) !== 0)
    }
    onPositionChanged: mouse => follow(canvas.toDoc(mouse.x, mouse.y), Math.hypot(mouse.x - start.x, mouse.y - start.y))
    onReleased: mouse => finish(Math.hypot(mouse.x - start.x, mouse.y - start.y))
}
