pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picture

    required property var things
    required property var devices
    required property var wallpaper
    required property string picked
    required property Menu menu
    signal chose(string id)
    signal placed(string id, point at, var settled)
    signal madeMain(string id)
    signal turnedOn(string id)
    signal advanced()

    readonly property var turnedOff: things.filter(thing => thing.use === "off")

    Group {
        anchors.fill: parent
    }

    ScreenStage {
        width: picture.width
        height: picture.height
        things: picture.things
        devices: picture.devices
        wallpaper: picture.wallpaper
        picked: picture.picked
        hint: picture.devices.length > 0 ? "Drag screens and devices to match how they sit around you. Drag the bar to choose the main screen."
                                         : "Drag screens to match how they sit around you. Drag the bar to choose the main screen."
        onChose: id => picture.chose(id)
        onPlaced: (id, at, settled) => picture.placed(id, at, settled)
        onMadeMain: id => picture.madeMain(id)
    }

    Row {
        x: picture.width - width - Tokens.arrangementButtonsInset
        y: Tokens.arrangementButtonsInset
        spacing: Tokens.controlGap
        GlyphButton {
            id: addButton
            visible: picture.turnedOff.length > 0
            filled: true
            glyph: Tokens.glyphPlus
            tip: "Turn on a screen"
            onClicked: {
                picture.menu.held = null
                picture.menu.under(addButton, picture.turnedOff.map(thing => [thing.name, () => picture.turnedOn(thing.id)]), "Turned off")
            }
        }
        GlyphButton {
            filled: true
            glyph: Tokens.glyphCog
            tip: "Advanced"
            onClicked: picture.advanced()
        }
    }
}
