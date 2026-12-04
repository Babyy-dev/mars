pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: sample

    required property var wallpaper
    property var look: null
    property real corner: Tokens.control

    property bool custom: false
    readonly property real paneCorner: 2
    readonly property real paneWidthShare: 0.5
    readonly property real paneHeightShare: 0.52
    readonly property point backPaneAt: Qt.point(0.12, 0.14)
    readonly property point frontPaneAt: Qt.point(0.36, 0.34)
    readonly property real blurMostShrink: 8
    readonly property real darkenStrength: 0.7
    readonly property int markSize: 20
    readonly property int sampleWidth: 56
    readonly property int sampleHeight: 36

    implicitWidth: sampleWidth
    implicitHeight: sampleHeight

    component Pane: Item {
        id: pane

        required property real groundShare
        required property point at
        required property Item behind

        readonly property real blur: sample.look ? sample.look.blur / 100 : 0
        readonly property real shrink: 1 + pane.blur * (sample.blurMostShrink - 1)

        x: Math.round(sample.width * pane.at.x)
        y: Math.round(sample.height * pane.at.y)
        width: Math.round(sample.width * sample.paneWidthShare)
        height: Math.round(sample.height * sample.paneHeightShare)

        ShaderEffectSource {
            anchors.fill: parent
            visible: pane.blur > 0
            sourceItem: pane.behind
            sourceRect: Qt.rect(pane.x, pane.y, pane.width, pane.height)
            textureSize: Qt.size(Math.max(1, Math.round(pane.width / pane.shrink)), Math.max(1, Math.round(pane.height / pane.shrink)))
            smooth: true
        }
        RoundedBox {
            anchors.fill: parent
            radius: sample.paneCorner
            color: Qt.rgba(0, 0, 0, sample.look ? sample.look.darken / 100 * sample.darkenStrength : 0)
        }
        GlassFace {
            anchors.fill: parent
            radius: sample.paneCorner
            ground: pane.groundShare
            rim: sample.look && sample.look.rim ? Tokens.glassRimLit : Theme.dark ? Tokens.glassRimDarkPlain : Tokens.glassRimLightPlain
            rimWidth: 1
        }
    }

    RecolouredPicture {
        id: picture
        anchors.fill: parent
        source: Tokens.wallpaperUrl(sample.wallpaper)
        radius: sample.corner
        shared: true
    }
    Item {
        anchors.fill: parent
        visible: !sample.custom
        Pane {
            groundShare: sample.look ? (sample.look.others_ground ?? sample.look.ground) / 100 : 1
            at: sample.backPaneAt
            behind: picture
        }
        Pane {
            groundShare: sample.look ? sample.look.ground / 100 : 1
            at: sample.frontPaneAt
            behind: picture
        }
    }
    GlassFace {
        anchors.centerIn: parent
        visible: sample.custom
        width: sample.markSize
        height: sample.markSize
        radius: sample.markSize / 2
        Glyph {
            anchors.centerIn: parent
            text: Tokens.glyphTune
            font.pixelSize: Tokens.secondary
            color: Theme.fg
        }
    }
}
