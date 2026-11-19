pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: hero
    property string title
    property Component trail: null
    readonly property real above: Tokens.heroAbove
    readonly property real below: Tokens.heroCompactBelow

    width: parent ? parent.width : implicitWidth
    height: Math.max(words.implicitHeight, trailer.height) + above + below

    Txt {
        id: words
        x: Tokens.heroInset
        y: hero.above + (hero.height - hero.above - hero.below - height) / 2
        role: "headline"
        text: hero.title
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
