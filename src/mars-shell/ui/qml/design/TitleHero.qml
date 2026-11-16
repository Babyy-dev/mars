pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: hero
    property string title
    property string summary
    property Component trail: null
    readonly property real above: Tokens.heroAbove
    readonly property real below: Tokens.heroCompactBelow

    width: parent ? parent.width : implicitWidth
    height: Math.max(words.implicitHeight, trailer.height) + above + below

    Column {
        id: words
        x: Tokens.heroInset
        width: hero.width - x - (trailer.width > 0 ? trailer.width + Tokens.heroEnd : Tokens.heroEnd)
        y: hero.above + (hero.height - hero.above - hero.below - height) / 2
        Txt { role: "headline"; text: hero.title }
        Txt { width: parent.width; role: "sub"; elide: Text.ElideRight; text: hero.summary }
    }
    Loader {
        id: trailer
        anchors.right: parent.right
        anchors.rightMargin: Tokens.heroEnd
        y: hero.above + (hero.height - hero.above - hero.below - height) / 2
        sourceComponent: hero.trail
        active: hero.trail !== null
    }
}
