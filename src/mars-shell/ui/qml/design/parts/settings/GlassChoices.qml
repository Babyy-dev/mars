pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: choices

    required property var wallpaper
    required property var presets
    property string chosen
    property var act: null
    property bool followsWindows: false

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
        GlassChoice {
            required property var modelData
            wallpaper: choices.wallpaper
            look: choices.presets[modelData.key] ?? null
            custom: modelData.key === "custom"
            name: modelData.name
            chosen: modelData.key === hold.shown
            busy: hold.holds(modelData.key)
            onPicked: hold.choose(modelData.key, choices.act)
        }
    }
}
