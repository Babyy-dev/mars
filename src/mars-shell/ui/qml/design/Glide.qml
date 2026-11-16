pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: glide
    visible: false

    property Flickable flickable
    readonly property bool running: spring.running
    readonly property real destination: spring.target

    function to(y: real, animate: bool): void {
        const f = flickable
        const top = f.originY - f.topMargin
        const bottom = top + Math.max(0, f.topMargin + f.contentHeight + f.bottomMargin - f.height)
        y = Math.max(top, Math.min(y, bottom))
        if (animate === false || !f.Window.window || !f.Window.window.visible) {
            spring.jump(y)
            f.contentY = y
            return
        }
        if (!spring.running)
            spring.jump(f.contentY)
        spring.target = y
    }

    function intoView(top: real, bottom: real, animate: bool): void {
        const view = spring.running ? spring.target : flickable.contentY
        if (top < view)
            to(top, animate)
        else if (bottom > view + flickable.height)
            to(bottom - flickable.height, animate)
    }

    function stop(): void { spring.stop() }

    Spring {
        id: spring
        feel: Feels.glide
        onValueChanged: if (running) glide.flickable.contentY = value
    }
}
