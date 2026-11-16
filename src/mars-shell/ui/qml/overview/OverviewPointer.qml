pragma ComponentBehavior: Bound
import QtQuick

MouseArea {
    id: pointer

    required property OverviewStage scene
    required property Overview overview

    hoverEnabled: true
    acceptedButtons: Qt.LeftButton | Qt.RightButton

    function hoverAt(x: real, y: real): void {
        if (!overview.interactive)
            return
        const found = scene.hit(x, y)
        overview.hover = found ? found.num : -1
        overview.hoverWindow = found && found.window ? found.window.address : ""
        if (found)
            overview.selected = -1
    }

    function lift(x: real, y: real): void {
        const press = scene.press
        if (!press.found || !press.found.window || Math.hypot(x - press.x, y - press.y) <= Tokens.overviewDragPx)
            return
        const r = scene.windowRect(press.found.card, press.found.window)
        scene.drag = { window: press.found.window, from: press.found.num,
                       grab: Qt.point(press.x - r.x, press.y - r.y), size: Qt.size(r.width, r.height) }
        if (press.found.num === overview.model.active)
            overview.composed = true
    }

    function drop(x: real, y: real): void {
        const drag = scene.drag
        const target = scene.hit(x, y)
        scene.forget()
        if (target && target.num !== drag.from)
            overview.moveWindow(drag.window, drag.from, target.num)
    }

    onPositionChanged: mouse => {
        if (!scene.press) {
            hoverAt(mouse.x, mouse.y)
            return
        }
        scene.pointer = Qt.point(mouse.x, mouse.y)
        if (!scene.drag)
            lift(mouse.x, mouse.y)
        if (scene.drag) {
            const target = scene.hit(mouse.x, mouse.y)
            overview.hover = target ? target.num : -1
            overview.hoverWindow = ""
        }
    }
    onPressed: mouse => {
        if (mouse.button !== Qt.LeftButton || !overview.interactive)
            return
        scene.press = { x: mouse.x, y: mouse.y, found: scene.hit(mouse.x, mouse.y) }
        scene.pointer = Qt.point(mouse.x, mouse.y)
    }
    onReleased: mouse => {
        if (mouse.button === Qt.RightButton) {
            overview.cancel(false)
            return
        }
        const press = scene.press
        if (!press)
            return
        if (scene.drag) {
            drop(mouse.x, mouse.y)
            return
        }
        scene.forget()
        if (!press.found)
            overview.cancel(false)
        else
            overview.choose(press.found.num, press.found.window ? press.found.window.address : "")
    }
    onExited: {
        overview.hover = -1
        overview.hoverWindow = ""
    }
}
