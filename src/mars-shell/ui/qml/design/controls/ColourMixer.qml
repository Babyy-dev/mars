pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: mixer

    property color colour: "black"
    property real hue: 0
    property real saturation: 0
    property real value: 0
    readonly property color mixed: Qt.hsva(hue, saturation, value, 1)
    readonly property string hex: mixed.toString().toUpperCase()
    readonly property bool dragging: plane.pressed || strip.pressed
    signal settled(color colour)

    readonly property real wide: 200
    readonly property real planeHeight: 132
    readonly property real stripHeight: 10
    readonly property real knob: 14
    readonly property real knobEdge: 2
    readonly property real knobShade: 0.35
    readonly property int hexDigits: 6
    readonly property real inner: wide - knob

    function take(given: color): void {
        if (given.hsvHue >= 0)
            hue = given.hsvHue
        saturation = given.hsvSaturation
        value = given.hsvValue
    }
    function share(at: real, length: real): real {
        return Math.max(0, Math.min(1, at / length))
    }
    function typed(text: string): void {
        const digits = text.replace("#", "")
        if (digits.length !== hexDigits)
            return
        const channel = start => parseInt(digits.substr(start, 2), 16) / 255
        take(Qt.rgba(channel(0), channel(2), channel(4), 1))
        settled(mixed)
    }

    onColourChanged: if (!dragging) take(colour)
    Component.onCompleted: take(colour)

    width: wide
    padding: knob / 2
    spacing: Tokens.fieldGap

    component Knob: RoundedBox {
        id: knobShape
        required property color fill
        width: mixer.knob
        height: mixer.knob
        radius: width / 2
        color: Qt.rgba(0, 0, 0, mixer.knobShade)
        RoundedBox {
            anchors.fill: parent
            anchors.margins: 1
            radius: width / 2
            color: knobShape.fill
            border.width: mixer.knobEdge
            border.color: "white"
        }
    }

    Item {
        width: mixer.inner
        height: mixer.planeHeight
        RoundedBox {
            anchors.fill: parent
            radius: Tokens.small
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: "white" }
                GradientStop { position: 1; color: Qt.hsva(mixer.hue, 1, 1, 1) }
            }
        }
        RoundedBox {
            anchors.fill: parent
            radius: Tokens.small
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0) }
                GradientStop { position: 1; color: "black" }
            }
        }
        Knob {
            x: mixer.saturation * parent.width - width / 2
            y: (1 - mixer.value) * parent.height - height / 2
            fill: mixer.mixed
        }
        MouseArea {
            id: plane
            anchors.fill: parent
            preventStealing: true
            function mix(x: real, y: real): void {
                mixer.saturation = mixer.share(x, plane.width)
                mixer.value = 1 - mixer.share(y, plane.height)
            }
            onPressed: mouse => mix(mouse.x, mouse.y)
            onPositionChanged: mouse => mix(mouse.x, mouse.y)
            onReleased: mixer.settled(mixer.mixed)
        }
    }

    Item {
        width: mixer.inner
        height: mixer.knob
        RoundedBox {
            y: (parent.height - height) / 2
            width: parent.width
            height: mixer.stripHeight
            radius: height / 2
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.hsva(0, 1, 1, 1) }
                GradientStop { position: 1 / 6; color: Qt.hsva(1 / 6, 1, 1, 1) }
                GradientStop { position: 2 / 6; color: Qt.hsva(2 / 6, 1, 1, 1) }
                GradientStop { position: 3 / 6; color: Qt.hsva(3 / 6, 1, 1, 1) }
                GradientStop { position: 4 / 6; color: Qt.hsva(4 / 6, 1, 1, 1) }
                GradientStop { position: 5 / 6; color: Qt.hsva(5 / 6, 1, 1, 1) }
                GradientStop { position: 1; color: Qt.hsva(1, 1, 1, 1) }
            }
        }
        Knob {
            x: mixer.hue * parent.width - width / 2
            fill: Qt.hsva(mixer.hue, 1, 1, 1)
        }
        MouseArea {
            id: strip
            anchors.fill: parent
            preventStealing: true
            onPressed: mouse => mixer.hue = mixer.share(mouse.x, strip.width)
            onPositionChanged: mouse => mixer.hue = mixer.share(mouse.x, strip.width)
            onReleased: mixer.settled(mixer.mixed)
        }
    }

    Field {
        id: hexField
        width: mixer.inner
        mono: true
        maxLength: mixer.hexDigits + 1
        placeholder: "#RRGGBB"
        validator: RegularExpressionValidator { regularExpression: /#?[0-9A-Fa-f]{6}/ }
        onAccepted: mixer.typed(hexField.text)
    }
    Binding {
        target: hexField
        property: "text"
        value: mixer.hex
        when: !hexField.focused
        restoreMode: Binding.RestoreNone
    }
}
