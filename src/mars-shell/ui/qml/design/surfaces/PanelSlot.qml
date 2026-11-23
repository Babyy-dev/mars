pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: slot

    required property string name
    default property Component panel
    property bool warm: false
    property bool keepsWindow: false
    readonly property bool keptWarm: warm && Shell.envInt("MARS_UI_ALL_COLD", 0) !== 1
    property int releaseMs: Shell.envInt("MARS_UI_RELEASE_MS", Tokens.releaseMs)
    property var object: null
    readonly property int collectAfterReleaseMs: 100
    readonly property bool made: object !== null
    readonly property bool isOpen: object !== null && object.isOpen === true
    readonly property var contentItem: object ? object.contentItem : null
    readonly property var surfaces: object && object.surfaces ? object.surfaces : []
    readonly property var window: object ? object.window : null
    signal released()

    function make(): var {
        if (object)
            return object
        const t0 = Shell.timing ? Shell.now() : 0
        const o = panel.createObject(slot)
        if (!o) {
            Shell.log(`${name}: its panel couldn't be made`)
            return null
        }
        object = o
        if (object.keepWindow !== undefined)
            object.keepWindow = keptWarm && Shell.envInt("MARS_UI_KEEP_WINDOWS", keepsWindow ? 1 : 0) === 1
        if (object.gone)
            object.gone.connect(slot.closed)
        if (Shell.timing)
            Shell.log(`timing ${name} made ${Shell.now().toFixed(6)} ${((Shell.now() - t0) * 1000).toFixed(2)}ms`)
        return o
    }

    function release(): void {
        if (!object || keptWarm || object.isOpen || object.shown)
            return
        const o = object
        object = null
        o.destroy()
        afterRelease.restart()
        released()
        if (Shell.timing || Shell.trace)
            Shell.log(`timing ${name} released ${Shell.now().toFixed(6)}`)
    }

    function closed(): void {
        if (!keptWarm)
            letGo.restart()
    }

    function open(a: var): void {
        letGo.stop()
        const o = make()
        if (o)
            o.open(a)
    }
    function toggle(a: var): void {
        if (object && object.isOpen)
            object.close()
        else
            open(a)
    }
    function close(): void {
        if (object)
            object.close()
    }
    function send(a: var): void {
        const o = make()
        if (o && o.send)
            o.send(a)
    }
    function target(): var { return make() }

    property Timer letGo: Timer {
        interval: slot.releaseMs
        onTriggered: slot.release()
    }

    property Timer afterRelease: Timer {
        interval: slot.collectAfterReleaseMs
        onTriggered: {
            gc()
            Shell.scheduleTrim()
        }
    }

    property Timer preload: Timer {
        interval: Tokens.warmAfterMs
        running: slot.keptWarm
        onTriggered: {
            slot.make()
            Shell.scheduleTrim()
        }
    }
}
