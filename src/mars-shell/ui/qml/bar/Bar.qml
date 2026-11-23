pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: bar

    readonly property string connector: Shell.barOf !== "" ? Shell.barOf : output

    name: "bar"
    layer: LayerSurface.Top
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    implicitHeight: Tokens.barHeight
    exclusiveZone: Tokens.barHeight
    keyboard: LayerSurface.KeyboardNone
    shown: Shell.barVisible

    function has(topic: string): bool {
        return Core.catalog.indexOf(topic) >= 0
    }

    Topic { id: session; name: bar.has("session") ? "session" : "" }
    Topic { id: swipe; name: bar.has("gesture.swipe") ? "gesture.swipe" : "" }
    Topic { id: monitors; name: bar.has("gesture.swipe") ? "hypr.monitors" : "" }

    BarFace {
        id: face
        width: bar.width
        height: bar.height
        connector: bar.connector
        output: bar.output
        locked: bar.locked
    }

    readonly property bool locked: !!session.data.locked

    readonly property bool focused: monitors.list.some(monitor => monitor.focused && monitor.id === bar.connector)
    Connections {
        target: swipe
        function onChanged() {
            const v = swipe.value
            if (!v || !bar.focused)
                return
            if (v.phase === "begin" || v.phase === "update")
                face.strip.follow(String(v.to ?? ""), v.progress ?? 0)
            else if (v.phase === "end")
                face.strip.release(v.to !== undefined && v.to !== null ? String(v.to) : "")
            else if (v.phase === "cancel")
                face.strip.release("")
        }
    }

    Component.onCompleted: {
        Shell.registerIcon(output, "notifications", face.logoIcon)
        Shell.registerIcon(output, "claude", face.claudeIcon.module)
        Shell.registerIcon(output, "calendar", face.clockIcon)
        Shell.registerIcon(output, "media", face.mediaIcon.module)
        Shell.registerIcon(output, "inbox", face.inboxIcon.module)
        Shell.registerIcon(output, "devices", face.devicesIcon)
        Shell.registerIcon(output, "fileops", face.fileJobsIcon)
        Shell.registerIcon(output, "vpn", face.vpnIcon)
        Shell.registerIcon(output, "wifi", face.wifiIcon)
        Shell.registerIcon(output, "sound", face.soundIcon)
        Shell.registerIcon(output, "bluetooth", face.bluetoothIcon)
        Shell.registerIcon(output, "power", face.batteryIcon.module)
    }
}
