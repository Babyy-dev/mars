pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: marquee

    property string text
    property real maxWidth: 240
    property bool running: false
    property color color: Theme.fg
    property alias font: label.font
    property alias num: label.num

    readonly property int pxPerSecond: 28
    readonly property int pauseMs: 2600
    readonly property int loopGap: 24
    readonly property int fadePx: 14

    readonly property real textWidth: label.implicitWidth
    readonly property bool overflows: textWidth > maxWidth
    readonly property bool scrolls: overflows && !Tokens.reducedMotion
    readonly property bool mapped: visible && Window.window !== null && Window.window.visible
    readonly property real loopLength: textWidth + loopGap
    readonly property real distanceFromRest: Math.min(offset, loopLength - offset)
    property real offset: 0
    property real _began: 0

    implicitWidth: Math.min(textWidth, maxWidth)
    implicitHeight: label.implicitHeight
    clip: overflows

    onTextChanged: restart()
    onRunningChanged: sync()
    onMappedChanged: sync()
    onScrollsChanged: sync()

    function restart(): void {
        offset = 0
        stepper.stop()
        pause.stop()
        sync()
    }

    function sync(): void {
        const wanted = running && mapped && scrolls
        if (!wanted) {
            pause.stop()
            if (offset === 0)
                stepper.stop()
            return
        }
        if (!stepper.running && !pause.running)
            pause.start()
    }

    function pixel(): real {
        return 1 / Shell.devicePixelRatio(marquee)
    }

    Timer {
        id: pause
        interval: marquee.pauseMs
        onTriggered: {
            marquee._began = Clock.monotonic()
            stepper.interval = Math.max(1, Math.round(1000 * marquee.pixel() / marquee.pxPerSecond))
            stepper.start()
        }
    }

    Timer {
        id: stepper
        repeat: true
        onTriggered: {
            const px = marquee.pixel()
            const off = Math.floor((Clock.monotonic() - marquee._began) * marquee.pxPerSecond / px) * px
            if (off >= marquee.loopLength) {
                marquee.offset = 0
                stop()
                marquee.sync()
                return
            }
            marquee.offset = off
        }
    }

    Item {
        id: strip
        width: marquee.width
        height: marquee.height
        layer.enabled: marquee.scrolls
        PixelSnap.active: layer.enabled
        layer.effect: ShaderEffect {
            property real fade: marquee.fadePx
            property real span: marquee.width
            property real fadeLeft: Math.min(1, marquee.distanceFromRest / marquee.fadePx)
            fragmentShader: "qrc:/shaders/edgefade.frag.qsb"
        }

        Txt {
            id: label
            x: -marquee.offset
            height: marquee.height
            visible: marquee.scrolls
            text: marquee.text
            color: marquee.color
        }
        Txt {
            x: -marquee.offset + marquee.loopLength
            height: marquee.height
            visible: marquee.scrolls
            text: marquee.text
            color: marquee.color
            font: label.font
        }
    }

    Txt {
        width: marquee.width
        height: marquee.height
        visible: !marquee.scrolls
        elide: Text.ElideRight
        text: marquee.text
        color: marquee.color
        font: label.font
    }
}
