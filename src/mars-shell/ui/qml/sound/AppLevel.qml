pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: app
    required property var stream
    property string playsOn
    property bool openable: true
    signal moved(real value)
    signal opened()

    iconNames: stream.icons
    lead: stream.glyph ?? ""
    title: playsOn !== "" ? `${stream.title} · ${playsOn}` : stream.title
    value: stream.value ?? ""
    valueNum: true
    size: "short"
    tip: stream.detail ?? ""
    chevron: openable
    clickable: openable
    onClicked: opened()
    below: Component {
        RowSlider {
            objectName: app.objectName + ".slider"
            from: 0; to: 1; step: 0.02
            value: Math.min(1, app.stream.volume)
            opacity: app.stream.muted ? 0.5 : 1
            onMoved: v => app.moved(v)
        }
    }
}
