pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picker

    required property Menu menu
    property color colour: "black"
    property string tip
    property bool busy: false
    property color mixed: colour
    readonly property bool mixing: menu.open && menu.overChoices === mixerCard
    signal picked(color colour)

    function open(): void {
        mixed = colour
        menu.overChoices = mixerCard
        menu.under(swatch, [], "")
    }

    implicitWidth: swatch.implicitWidth
    implicitHeight: swatch.implicitHeight

    Swatch {
        id: swatch
        colour: picker.mixing ? picker.mixed : picker.colour
        busy: picker.busy
        tip: picker.tip
        onPicked: picker.open()
    }

    Component {
        id: mixerCard
        ColourMixer {
            id: mixer
            colour: picker.colour
            onMixedChanged: picker.mixed = mixer.mixed
            onSettled: settledColour => picker.picked(settledColour)
        }
    }
}
