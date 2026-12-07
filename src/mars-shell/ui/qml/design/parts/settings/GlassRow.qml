pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var wallpaper
    required property var presets
    required property string chosen
    property var act: null
    property bool followsWindows: false
    property string barShape: ""
    property bool solidBar: false

    readonly property var sentences: ({
        follow: "Matches the windows' glass.",
        solid: "Nothing shows through.",
        frosted: row.followsWindows ? "Soft and calm." : "Soft and calm. The default.",
        clear: "Like glass: sharp behind, darker, lit at the edges.",
        custom: "Set each part yourself."
    })

    title: "Glass"
    sub: row.sentences[row.chosen] ?? ""
    fitsTrail: true
    trail: Component {
        GlassChoices {
            wallpaper: row.wallpaper
            presets: row.presets
            chosen: row.chosen
            act: row.act
            followsWindows: row.followsWindows
            barShape: row.barShape
            solidBar: row.solidBar
        }
    }
}
