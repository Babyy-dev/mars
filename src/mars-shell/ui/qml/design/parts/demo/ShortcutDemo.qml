pragma ComponentBehavior: Bound
import QtQuick
import QtCore
import "ShortcutScripts.js" as Scripts

Item {
    id: demo

    required property var binding

    readonly property list<string> caps: binding.combos.length > 0 ? Array.from(binding.combos[0]) : []
    readonly property int fingersAt: caps.findIndex(cap => cap.endsWith(" fingers"))
    readonly property bool gesture: fingersAt >= 0
    readonly property list<string> keyCaps: gesture ? caps.slice(0, fingersAt) : caps
    readonly property int mods: gesture ? keyCaps.length : Math.max(0, caps.length - 1)
    readonly property var script: Scripts.script(binding.demo ?? "")
    readonly property bool playing: visible && Window.window !== null && Window.window.visible
    readonly property url wallpaper: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/mars/theme/wallpaper"
    readonly property real dpr: Window.window ? Window.window.devicePixelRatio : 1

    property var scene: Scripts.start(script)
    property var steps: []
    property int next: 0
    property list<bool> down: []
    property string pressedText
    property var touch: ({ n: 0, x: 0.5, y: 0.5, spread: 0, down: false })
    property bool ending: false

    implicitHeight: Tokens.demoHeight + 2 * Tokens.pad

    function begin(): void {
        scene = Scripts.start(script)
        steps = Scripts.steps(script, mods, caps[caps.length - 1] ?? "")
        next = 0
        down = keyCaps.map(() => false)
        pressedText = steps.find(step => step.key)?.key ?? ""
        touch = { n: parseInt(caps[fingersAt] ?? "0") || 0, x: 0.5, y: 0.5, spread: 0, down: false }
        ending = false
        zoom.jump(1)
        scenery.active = false
        scenery.active = true
        veil.target = 1
        schedule()
    }
    function schedule(): void {
        clock.interval = next < steps.length ? steps[next].wait : Tokens.demoVeilMs
        clock.restart()
    }
    function advance(): void {
        if (ending) {
            begin()
            return
        }
        if (next >= steps.length) {
            ending = true
            veil.target = 0
            schedule()
            return
        }
        perform(steps[next])
        next += 1
        schedule()
    }
    function perform(step: var): void {
        const pressed = Array.from(down)
        if (step.hold !== undefined)
            pressed[step.hold] = true
        if (step.key !== undefined) {
            pressedText = step.key ?? pressedText
            pressed[pressed.length - 1] = true
        }
        if (step.lift)
            pressed[pressed.length - 1] = false
        down = step.release ? pressed.map(() => false) : pressed
        if (step.touch || step.slide || step.untouch)
            touch = Object.assign({}, touch, step.touch ?? step.slide ?? {}, { down: !step.untouch })
        if (step.set)
            scene = Scripts.merged(scene, step.set)
    }

    onPlayingChanged: playing ? begin() : clock.stop()
    Component.onCompleted: if (playing) begin()

    Timer { id: clock; onTriggered: demo.advance() }
    Spring { id: veil; feel: Feels.fade; target: 1 }
    Spring { id: zoom; feel: Feels.glide; target: demo.scene.zoom }

    Column {
        x: Tokens.pad
        width: stage.x - 2 * Tokens.pad
        anchors.verticalCenter: stage.verticalCenter
        spacing: Tokens.demoInputGap

        DemoKeys {
            visible: demo.keyCaps.length > 0
            anchors.horizontalCenter: parent.horizontalCenter
            caps: demo.keyCaps
            down: demo.down
            pressedText: demo.pressedText
        }
        DemoTouchpad {
            visible: demo.gesture
            anchors.horizontalCenter: parent.horizontalCenter
            fingers: demo.touch.n
            at: Qt.point(demo.touch.x, demo.touch.y)
            spread: demo.touch.spread
            touching: demo.touch.down
        }
        Txt {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            role: "sub"
            text: Scripts.said(demo.script, demo.caps)
        }
    }

    Item {
        id: stage
        x: demo.width - width - Tokens.pad
        y: Tokens.pad
        width: Tokens.demoWidth
        height: Tokens.demoHeight

        RoundedLayer {
            anchors.fill: parent

            Item {
                anchors.fill: parent
                transform: Scale {
                    origin.x: scenery.item ? (scenery.item as DemoScreen).zoomOrigin.x : 0
                    origin.y: scenery.item ? (scenery.item as DemoScreen).zoomOrigin.y : 0
                    xScale: zoom.value
                    yScale: zoom.value
                }
                Image {
                    anchors.fill: parent
                    source: demo.wallpaper
                    sourceSize: Qt.size(Math.ceil(width * demo.dpr), Math.ceil(height * demo.dpr))
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    cache: false
                }
                Loader {
                    id: scenery
                    anchors.fill: parent
                    opacity: Math.max(0, veil.value)
                    active: false
                    sourceComponent: DemoScreen {
                        scene: demo.scene
                    }
                }
            }
        }
        Rectangle {
            anchors.fill: parent
            radius: Tokens.inner
            color: "transparent"
            border.width: 1
            border.color: Theme.alpha(Theme.fg, Tokens.divider)
        }
    }
}
