pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: choices

    required property var wallpaper
    required property var presets
    property string chosen
    property var act: null
    property bool followsWindows: false
    property string barShape: ""
    property bool solidBar: false

    readonly property var ownLooks: [
        { key: "solid", name: "Solid" },
        { key: "frosted", name: "Frosted" },
        { key: "clear", name: "Clear" },
        { key: "custom", name: "Custom" }
    ]
    readonly property var looks: followsWindows ? [{ key: "follow", name: "Follow windows" }].concat(ownLooks) : ownLooks

    spacing: Tokens.trailGap

    HeldPick { id: hold; inEffect: choices.chosen }

    Repeater {
        model: choices.looks
        SampleChoice {
            id: choice
            required property var modelData
            name: choice.modelData.name
            chosen: choice.modelData.key === hold.shown
            busy: hold.holds(choice.modelData.key)
            onPicked: hold.choose(choice.modelData.key, choices.act)

            GlassSample {
                anchors.fill: parent
                corner: choice.corner
                wallpaper: choices.wallpaper
                look: choices.presets[choice.modelData.key] ?? null
                custom: choice.modelData.key === "custom"
                barShape: choices.barShape
                solidBar: choices.solidBar
            }
        }
    }
}
