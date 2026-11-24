pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: trash

    required property FileBrowser browser
    readonly property var place: ({ topic: "trash.items/deleted-desc", name: "Trash", glyph: "trash", empty: "The Trash is empty" })
    readonly property int count: summary.data.count ?? 0
    readonly property var trashes: summary.data.trashes ?? []

    padX: Tokens.small
    Accessible.name: trash.place.name
    selected: carry.hot || browser.elsewhere?.topic === place.topic
    onClicked: browser.goElsewhere(place)

    Topic { id: summary; name: "trash.summary/all" }

    SideLabel {
        glyph: Tokens.placeGlyph(trash.place.glyph)
        text: trash.place.name
        strong: trash.selected
        Txt {
            visible: trash.count > 0
            role: "sub"
            num: true
            text: trash.count
        }
    }
    FileCarry {
        id: carry
        parent: trash
        anchors.fill: parent
        browser: trash.browser
        into: "trash:"
    }
}
