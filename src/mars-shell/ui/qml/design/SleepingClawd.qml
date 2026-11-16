pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: vacant
    property string text
    width: parent ? parent.width : implicitWidth
    height: Tokens.vacantHeight
    radius: Tokens.inner
    color: Theme.alpha(Theme.fg, Tokens.fill)
    Column {
        anchors.centerIn: parent
        spacing: Tokens.heroBelow
        Clawd {
            anchors.horizontalCenter: parent.horizontalCenter
            size: Tokens.clawdVacant
            lively: true
            headroom: Tokens.clawdHeadroom
            mode: "sleeping"
            color: Theme.alpha(Theme.fg, Tokens.quietAlpha)
        }
        Txt { anchors.horizontalCenter: parent.horizontalCenter; role: "sub"; text: vacant.text }
    }
}
