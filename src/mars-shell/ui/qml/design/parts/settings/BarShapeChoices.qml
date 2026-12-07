pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: choices

    required property var wallpaper
    property var look: null
    property bool solid: false
    property string chosen
    property var act: null

    readonly property var shapes: [
        { key: "full", name: "Full bar" },
        { key: "floating", name: "Floating" },
        { key: "islands", name: "Islands" }
    ]

    spacing: Tokens.trailGap

    HeldPick { id: hold; inEffect: choices.chosen }

    Repeater {
        model: choices.shapes
        SampleChoice {
            id: choice
            required property var modelData
            name: choice.modelData.name
            chosen: choice.modelData.key === hold.shown
            busy: hold.holds(choice.modelData.key)
            onPicked: hold.choose(choice.modelData.key, choices.act)

            WallpaperSample {
                id: backdrop
                anchors.fill: parent
                radius: choice.corner
                wallpaper: choices.wallpaper

                BarShapeSample {
                    anchors.fill: parent
                    behind: backdrop.picture
                    shape: choice.modelData.key
                    look: choices.look
                    solid: choices.solid
                }
            }
        }
    }
}
