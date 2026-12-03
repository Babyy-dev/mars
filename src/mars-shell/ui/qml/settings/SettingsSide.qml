pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: side

    required property var sections
    required property string current
    required property string schemeName
    required property bool lively
    signal picked(string key)

    FlowTile {
        id: hero
        x: Tokens.settingsSideX
        y: Tokens.settingsSideY
        width: side.width - 2 * Tokens.settingsSideX
        height: Tokens.settingsHero
        running: side.lively
        title: "Settings"
        sub: side.schemeName
    }

    ScrollBox {
        id: scroll
        x: Tokens.settingsSideX
        y: hero.y + hero.height + Tokens.settingsHeroBelow
        width: side.width - 2 * Tokens.settingsSideX
        height: side.height - y - Tokens.settingsSideY
        Repeater {
            model: side.sections
            Column {
                id: entry
                required property var modelData
                required property int index
                readonly property bool chosen: modelData.key === side.current
                width: scroll.width
                onChosenChanged: if (chosen) scroll.reveal(entry, true)
                Header {
                    visible: entry.index === 0 || side.sections[entry.index - 1].heading !== entry.modelData.heading
                    first: entry.index === 0
                    text: entry.modelData.heading
                }
                ListRow {
                    id: row
                    padX: Tokens.pad
                    selected: entry.chosen
                    onClicked: side.picked(entry.modelData.key)
                    SideLabel {
                        glyph: entry.modelData.glyph
                        text: entry.modelData.name
                        strong: row.selected
                    }
                }
            }
        }
    }

    Hairline {
        vertical: true
        anchors.right: parent.right
        height: parent.height
    }
}
