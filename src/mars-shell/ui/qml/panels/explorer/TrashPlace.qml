pragma ComponentBehavior: Bound
import QtQuick

PlaceRow {
    id: trash

    readonly property var place: ({ topic: "trash.items/deleted-desc", name: "Trash", glyph: "trash", empty: "The Trash is empty" })
    readonly property int count: summary.data.count ?? 0
    readonly property var trashes: summary.data.trashes ?? []

    name: place.name
    glyph: place.glyph
    into: "trash:"
    here: browser.elsewhere?.topic === place.topic
    onClicked: browser.goElsewhere(place)
    trail: Txt {
        visible: trash.count > 0
        role: "sub"
        num: true
        text: trash.count
    }

    Topic { id: summary; name: "trash.summary/all" }
}
