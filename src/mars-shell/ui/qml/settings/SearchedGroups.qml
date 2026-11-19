pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: searched

    required property string emptyText
    required property Component row
    property var groups: []
    property string error
    readonly property RowAccordion accordion: rowAccordion
    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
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
        box: list
    }

    Field {
        id: query
        x: searched.inset
        y: Tokens.settingsPaneX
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
    Txt {
        id: failure
        x: searched.inset + Tokens.pad
        y: query.y + query.height
        width: searched.contentWidth - 2 * Tokens.pad
        topPadding: Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: searched.error
    }
    FadeEdges {
        y: failure.y + (failure.visible ? failure.implicitHeight : 0)
        width: searched.width
        height: searched.height - y
        fade: Tokens.groupGap
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height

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
    }
}
