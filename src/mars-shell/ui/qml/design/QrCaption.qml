pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: caption
    property string name
    property string password
    property string note
    Txt { anchors.horizontalCenter: parent.horizontalCenter; role: "headline"; text: caption.name }
    Txt {
        anchors.horizontalCenter: parent.horizontalCenter
        topPadding: Tokens.subLeadGap
        font.family: Tokens.fontMono
        font.pixelSize: Tokens.title
        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        text: caption.password
    }
    Footer { visible: caption.note !== ""; x: 0; width: implicitWidth; topPadding: Tokens.qrCaptionGap; text: caption.note }
}
