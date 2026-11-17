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
        y: Tokens.settingsSideTop
        width: side.width - 2 * Tokens.settingsSideX
        height: Tokens.settingsHero
        running: side.lively
        title: "Settings"
        sub: side.schemeName
    }

    Column {
        x: Tokens.settingsSideX
        y: hero.y + hero.height + Tokens.settingsHeroBelow
        width: side.width - 2 * Tokens.settingsSideX
        Repeater {
            model: side.sections
            Column {
                id: entry
                required property var modelData
                required property int index
                width: parent.width
                Header {
                    visible: entry.index === 0 || side.sections[entry.index - 1].heading !== entry.modelData.heading
                    first: entry.index === 0
                    text: entry.modelData.heading
                }
                ListRow {
                    id: row
                    padX: Tokens.pad
                    selected: entry.modelData.key === side.current
                    onClicked: side.picked(entry.modelData.key)
                    Row {
                        spacing: Tokens.iconGap
                        Glyph {
                            anchors.verticalCenter: parent.verticalCenter
                            width: Tokens.leadIcon
                            text: entry.modelData.glyph
                        }
                        Txt {
                            anchors.verticalCenter: parent.verticalCenter
                            role: row.selected ? "strong" : ""
                            text: entry.modelData.name
                        }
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
