pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: accents

    required property var colors
    required property string chosen
    required property string pending
    signal picked(string role)

    readonly property list<string> offered: ["accent_alt", "accent_dim", "teal", "green", "yellow", "orange", "red", "purple"]

    SettingsRow {
        title: "Accent"
        size: "tall"
        trail: Component {
            Row {
                spacing: Tokens.controlGap
                Swatch {
                    text: "Scheme's own"
                    chosen: accents.chosen === ""
                    onPicked: accents.picked("")
                }
                Repeater {
                    model: accents.offered
                    Swatch {
                        required property string modelData
                        colour: accents.colors[modelData] ?? Theme.fg
                        chosen: modelData === accents.chosen
                        busy: modelData === accents.pending
                        tip: modelData.replace("_", " ")
                        onPicked: accents.picked(modelData)
                    }
                }
            }
        }
    }
}
