pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: side

    required property string current
    required property var categories
    required property int updatesWaiting
    readonly property string query: search.text
    readonly property var entries: [
        { place: "today", name: "Today", glyph: Tokens.glyphToday, waiting: 0, category: false },
        { place: "installed", name: "Installed", glyph: Tokens.glyphInstalled, waiting: updatesWaiting, category: false }
    ].concat(categories.map(category => ({ place: `category:${category.id}`, name: category.name, glyph: category.glyph, waiting: 0, category: true })))
    signal picked(string place)
    signal stepAsked()

    function typeIntoSearch(letter: string): void {
        search.setText(search.text + letter)
        search.focusField()
    }
    function clearSearch(): void { search.clear() }

    Column {
        x: Tokens.pad
        y: Tokens.pad
        width: side.width - 2 * Tokens.pad

        Field {
            id: search
            width: parent.width
            kind: "search"
            placeholder: "Search apps and packages"
            onKeyPressed: event => {
                if (event.key === Qt.Key_Down) {
                    event.accepted = true
                    side.stepAsked()
                }
            }
        }
        Gap { wide: false }
        Repeater {
            model: side.entries
            Column {
                id: entry
                required property var modelData
                required property int index
                width: parent.width
                Header {
                    visible: entry.modelData.category && !side.entries[entry.index - 1].category
                    text: "Categories"
                }
                ListRow {
                    id: row
                    padX: Tokens.pad
                    selected: side.query === "" && entry.modelData.place === side.current
                    onClicked: side.picked(entry.modelData.place)
                    SideLabel {
                        glyph: entry.modelData.glyph
                        text: entry.modelData.name
                        strong: row.selected
                        Txt {
                            visible: entry.modelData.waiting > 0
                            role: "sub"
                            num: true
                            text: Format.number(entry.modelData.waiting)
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
