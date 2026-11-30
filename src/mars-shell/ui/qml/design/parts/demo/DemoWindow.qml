pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: window

    required property string app
    required property rect place
    property bool shown: true
    property bool focused: false
    property bool lifted: false
    property bool held: false
    property point moveFeel: Feels.glide
    property bool solid: false
    property bool flash: false
    property int tabs: 0
    property int tab: 0
    property int typed: 0
    property bool marked: false

    readonly property real border: 1
    readonly property real corner: 5
    readonly property real tabHeight: 7
    readonly property real tabGap: 2
    readonly property real tabThick: 3
    readonly property real arriveFrom: 0.86
    readonly property real translucent: 0.88
    readonly property real restingShadow: 0.55
    readonly property real flashAlpha: 0.85

    x: px.value
    y: py.value
    width: Math.max(0, pw.value)
    height: Math.max(0, ph.value)
    scale: (arriveFrom + (1 - arriveFrom) * arrival.value) * (1 + Tokens.demoLift * hold.value)
    opacity: Math.max(0, fade.value)
    visible: opacity > 0.01

    function fling(speed: point): void {
        px.speed = speed.x
        py.speed = speed.y
    }

    Spring { id: px; feel: window.moveFeel; target: window.place.x }
    Spring { id: py; feel: window.moveFeel; target: window.place.y }
    Spring { id: pw; feel: Feels.glide; target: window.place.width }
    Spring { id: ph; feel: Feels.glide; target: window.place.height }
    Spring { id: arrival; feel: window.shown ? Tokens.springy(Feels.enter) : Feels.leave; target: window.shown ? 1 : 0 }
    Spring { id: fade; feel: Feels.fade; target: window.shown ? 1 : 0 }
    Spring { id: alpha; feel: Feels.glide; target: window.solid ? 1 : window.translucent }
    Spring { id: lit; feel: Feels.fade; target: window.focused ? 1 : 0 }
    Spring { id: lift; feel: Feels.glide; target: window.lifted ? 1 : 0 }
    Spring { id: hold; feel: Tokens.springy(Feels.thrown); target: window.held ? 1 : 0 }
    Spring { id: flashing; feel: Feels.fade; target: window.flash ? 1 : 0 }

    Shadow {
        card: window
        radius: window.corner
        layers: [[3, 12, 0.35], [0, 0, 0]]
        room: [14, 10, 20]
        opacity: window.restingShadow + (1 - window.restingShadow) * Tokens.unit(Math.max(lift.value, hold.value))
    }
    RoundedLayer {
        anchors.fill: parent
        radius: window.corner
        color: Theme.alpha(Theme.bg, alpha.value)
        layer.smooth: true

        Row {
            visible: window.tabs > 0
            x: window.tabGap
            y: (window.tabHeight - window.tabThick) / 2
            spacing: window.tabGap
            Repeater {
                model: window.tabs
                SketchLine {
                    required property int index
                    length: (window.width - (window.tabs + 1) * window.tabGap) / window.tabs
                    thick: window.tabThick
                    color: index === window.tab ? Theme.accent : Theme.alpha(Theme.fg, Tokens.selected)
                    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
                }
            }
        }
        DemoApp {
            y: window.tabs > 0 ? window.tabHeight : 0
            width: parent.width
            height: parent.height - y
            app: window.app
            typed: window.typed
            marked: window.marked
        }
        Rectangle {
            anchors.fill: parent
            color: Theme.fgBright
            opacity: flashing.value * window.flashAlpha
        }
    }
    RingEdge {
        anchors.fill: parent
        radius: window.corner
        thickness: window.border
        color: Qt.tint(Theme.alpha(Theme.fg, Tokens.demoEdgeAlpha), Theme.alpha(Theme.accent, lit.value))
    }
}
