pragma ComponentBehavior: Bound
import QtQuick

LevelRow {
    id: app
    required property var stream
    property string playsOn
    property bool openable: true
    signal opened()

    iconNames: stream.icons
    lead: stream.glyph ?? ""
    title: playsOn !== "" ? `${stream.title} · ${playsOn}` : stream.title
    value: stream.value ?? ""
    amount: stream.volume
    muted: stream.muted
    tip: stream.detail ?? ""
    chevron: openable
    clickable: openable
    onClicked: opened()
}
