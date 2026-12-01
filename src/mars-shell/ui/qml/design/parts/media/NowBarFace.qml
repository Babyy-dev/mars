pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: face

    required property NowBar nowBar

    readonly property real lyricsBrighter: 1.2
    readonly property real lyricsDarker: 0.8

    RoundedBox {
        anchors.fill: parent
        radius: face.nowBar.lerp(face.nowBar.pillArt / 2, face.nowBar.cardCorner, face.nowBar.opened)
        gradient: Gradient {
            GradientStop { position: 0.5; color: "transparent" }
            GradientStop { position: 1; color: Qt.rgba(0, 0, 0, face.nowBar.shadeAlpha * face.nowBar.opened) }
        }
    }
    Column {
        x: face.nowBar.cardTextPad
        width: parent.width - 2 * face.nowBar.cardTextPad
        anchors.bottom: parent.bottom
        anchors.bottomMargin: face.nowBar.cardTextPad
        spacing: 4
        opacity: face.nowBar.ease(0.6, 1, face.nowBar.t) * (1 - face.nowBar.flipped)
        visible: opacity > 0
        Repeater {
            model: [[face.nowBar.now.title ?? "", 26, true, 1], [face.nowBar.now.subtitle ?? "", 17, false, 0.75]]
            Text {
                required property var modelData
                width: parent.width
                visible: modelData[0] !== ""
                text: modelData[0]
                color: Qt.rgba(1, 1, 1, modelData[3])
                font.family: Tokens.fontText
                font.pixelSize: modelData[1]
                font.weight: modelData[2] ? Font.Bold : Tokens.weight
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
                renderType: Text.NativeRendering
            }
        }
    }
    RoundedBox {
        anchors.fill: parent
        radius: face.nowBar.cardCorner
        opacity: face.nowBar.flipped
        visible: opacity > 0
        gradient: Gradient {
            GradientStop { position: 0; color: face.nowBar.scaled(face.nowBar.mean, face.nowBar.lyricsDim * face.lyricsBrighter) }
            GradientStop { position: 1; color: face.nowBar.scaled(face.nowBar.mean, face.nowBar.lyricsDim * face.lyricsDarker) }
        }
        NowBarLyrics {
            width: face.nowBar.card
            height: face.nowBar.card
            transformOrigin: Item.TopLeft
            scale: parent.width / face.nowBar.card
            lyrics: face.nowBar.lyrics
            position: face.nowBar.position
            flipped: face.nowBar.flipped
        }
    }
}
