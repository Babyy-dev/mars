pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: hero
    property string mode: "quiet"
    property string summary
    property bool compact: false
    property bool lively: false
    property Component trail: null
    readonly property real above: compact ? Tokens.heroCompactAbove : Tokens.heroAbove
    readonly property real below: compact ? Tokens.heroCompactBelow : Tokens.heroBelow
    function wave(): void { clawd.wave() }
    function hop(): void { clawd.hop() }

    width: parent ? parent.width : implicitWidth
    height: Math.max(clawd.height, words.implicitHeight, trailer.height) + above + below

    Clawd {
        id: clawd
        x: Tokens.heroInset
        y: hero.above + (hero.height - hero.above - hero.below - height) / 2
        size: hero.compact ? Tokens.clawdCompact : Tokens.clawdHero
        lively: hero.lively
        mode: hero.mode
        color: mode === "needs" ? Tokens.clawdColour : mode === "quiet" ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fg
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Column {
        id: words
        x: clawd.x + clawd.width + Tokens.heroClawdGap
        width: hero.width - x - (trailer.width > 0 ? trailer.width + Tokens.heroEnd : Tokens.heroEnd)
        y: hero.above + (hero.height - hero.above - hero.below - height) / 2
        Txt { role: "headline"; text: "Claude" }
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
