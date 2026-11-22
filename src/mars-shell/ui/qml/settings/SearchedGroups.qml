pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: searched

    required property string emptyText
    required property Component row
    property var groups: []
    readonly property RowAccordion accordion: rowAccordion
    readonly property list<string> words: query.text.toLowerCase().split(/\s+/).filter(word => word !== "")
    readonly property int firstShownGroup: groups.findIndex(group => shows(group))

    function matches(item: var): bool {
        return words.every(word => item.search.includes(word))
    }
    function shows(group: var): bool {
        return group.items.some(item => matches(item))
    }

    Component.onCompleted: query.focusField()
    onVisibleChanged: {
        if (visible)
            query.focusField()
    }

    RowAccordion {
        id: rowAccordion
        box: searched.scroller
    }

    head: Field {
        id: query
        x: searched.inset
        width: searched.contentWidth
        kind: "search"
        placeholder: "Search"
        onKeyPressed: event => {
            if (event.key === Qt.Key_Escape && query.text !== "") {
                query.clear()
                event.accepted = true
            }
        }
    }

    Gap { height: Tokens.groupGap }
    EmptyState {
        visible: searched.groups.length > 0 && searched.firstShownGroup < 0
        glyph: Tokens.glyphSearch
        text: searched.emptyText
    }
    Repeater {
        model: searched.groups
        Column {
            id: group
            required property var modelData
            required property int index
            x: searched.inset
            width: searched.contentWidth
            visible: searched.shows(modelData)
            Header {
                text: group.modelData.name
                first: group.index === searched.firstShownGroup
                above: Tokens.groupGap
            }
            Repeater {
                model: group.modelData.items
                delegate: searched.row
            }
        }
    }
    Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
}
