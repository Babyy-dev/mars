pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: recent

    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)

    readonly property real columnWidth: Math.min(Tokens.storePageWidth, width - 2 * Tokens.storePageX)
    readonly property real columnX: (width - columnWidth) / 2

    Topic { id: recentTopic; name: "store.recent" }

    ScrollList {
        anchors.fill: parent
        indent: recent.columnX
        model: recentTopic.rows
        header: Column {
            width: recent.columnWidth
            topPadding: Tokens.storePageTop
            bottomPadding: Tokens.storeTitleBelow
            Txt { role: "display"; text: "Recently updated" }
            Txt { role: "sub"; text: "Updated in the last two weeks" }
            EmptyState {
                visible: recentTopic.ready && recentTopic.rows.count === 0
                glyph: Tokens.glyphApps
                text: "No app was updated in the last two weeks"
            }
        }
        footer: Item { height: Tokens.storePageBottom }
        delegate: AppRow {
            id: recentRow
            width: recent.columnWidth
            line: recentRow.row.version ?? ""
            onAimed: (source, parts, corner, id) => recent.aimed(source, parts, corner, id)
            onPicked: (source, parts, corner, id) => recent.picked(source, parts, corner, id)
            onInstallAsked: id => recent.installAsked(id)
        }
    }
}
