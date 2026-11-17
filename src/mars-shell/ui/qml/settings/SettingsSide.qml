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
        Header {
            first: true
            text: "Look"
        }
        Repeater {
            model: side.sections
            ListRow {
                id: row
                required property var modelData
                padX: Tokens.pad
                selected: modelData.key === side.current
                onClicked: side.picked(modelData.key)
                Row {
                    spacing: Tokens.iconGap
                    Glyph {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Tokens.leadIcon
                        text: row.modelData.glyph
                    }
                    Txt {
                        anchors.verticalCenter: parent.verticalCenter
                        role: row.selected ? "strong" : ""
                        text: row.modelData.name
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
