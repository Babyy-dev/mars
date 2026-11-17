pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property list<string> words: query.text.toLowerCase().split(/\s+/).filter(word => word !== "")
    readonly property int firstShownGroup: groups.findIndex(group => shows(group))
    readonly property bool coreConnected: Core.connected
    property var groups: []
    property string error

    function matches(binding: var): bool {
        const keys = Array.from(binding.combos, combo => Array.from(combo).join(" ")).join(" ")
        const text = `${binding.description} ${keys}`.toLowerCase()
        return words.every(word => text.includes(word))
    }
    function shows(group: var): bool {
        return group.bindings.some(binding => matches(binding))
    }

    function readBindings(): void {
        if (!coreConnected)
            return
        Core.call("hypr.bindings", {}, (ok, reply) => {
            page.error = ok ? "" : reply.msg ?? reply.code ?? ""
            if (ok)
                page.groups = reply.groups
        })
    }

    Component.onCompleted: {
        query.focusField()
        readBindings()
    }
    onCoreConnectedChanged: readBindings()
    onVisibleChanged: {
        if (visible)
            query.focusField()
    }

    RowAccordion {
        id: accordion
        box: list
    }

    Field {
        id: query
        x: page.inset
        y: Tokens.settingsPaneX
        width: page.contentWidth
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
        x: page.inset + Tokens.pad
        y: query.y + query.height
        width: page.contentWidth - 2 * Tokens.pad
        topPadding: Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: failure.y + (failure.visible ? failure.implicitHeight : 0)
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height

            Gap { height: Tokens.groupGap }
            EmptyState {
                visible: page.groups.length > 0 && page.firstShownGroup < 0
                glyph: Tokens.glyphSearch
                text: "No shortcuts"
            }
            Repeater {
                model: page.groups
                Column {
                    id: group
                    required property var modelData
                    required property int index
                    x: page.inset
                    width: page.contentWidth
                    visible: page.shows(modelData)
                    Header {
                        text: group.modelData.name
                        first: group.index === page.firstShownGroup
                        above: Tokens.groupGap
                    }
                    Repeater {
                        model: group.modelData.bindings
                        SettingsRow {
                            id: row
                            required property var modelData
                            readonly property string key: `${group.modelData.name}\t${modelData.description}`
                            visible: page.matches(modelData)
                            title: modelData.description
                            clickable: true
                            expanded: accordion.opened === key
                            onClicked: accordion.toggle(row, key)
                            trail: Component {
                                KeyCombos { combos: row.modelData.combos }
                            }
                            detail: Component {
                                ShortcutDemo { binding: row.modelData }
                            }
                        }
                    }
                }
            }
            Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
        }
    }
}
