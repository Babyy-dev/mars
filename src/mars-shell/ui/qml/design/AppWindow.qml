pragma ComponentBehavior: Bound
import QtQuick

AppSurface {
    id: app

    function open(): void {
        if (shown)
            raise()
        shown = true
        Shell.setShown(name, true)
    }
    function close(): void {
        shown = false
        Shell.setShown(name, false)
    }
    function toggle(): void { shown ? close() : open() }
    onClosed: Shell.setShown(name, false)

    GlassFace {
        width: app.width
        height: app.height
        radius: 0
        edgeAlpha: 0
    }
}
