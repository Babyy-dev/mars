pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    property var brand: null
    readonly property string colour: brand ? (Theme.dark ? brand.dark : brand.light) : ""
    readonly property real lightArt: 0.6
    readonly property bool exists: colour !== ""
    readonly property color art: exists ? colour : Theme.bgAlt
    readonly property bool light: 0.2126 * art.r + 0.7152 * art.g + 0.0722 * art.b > lightArt
    readonly property color ink: light === Theme.dark ? Theme.bg : Theme.fg
    readonly property color dangerInk: exists ? ink : Tokens.tone("danger", ink)
}
