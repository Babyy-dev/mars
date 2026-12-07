pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pane

    required property Item behind
    required property rect area
    required property real corner
    property var look: null
    property real ground: 1

    readonly property real blurMostShrink: 8
    readonly property real darkenStrength: 0.7
    readonly property real blur: pane.look ? pane.look.blur / 100 : 0
    readonly property real shrink: 1 + pane.blur * (pane.blurMostShrink - 1)

    x: Math.round(pane.behind.width * pane.area.x)
    y: Math.round(pane.behind.height * pane.area.y)
    width: Math.round(pane.behind.width * pane.area.width)
    height: Math.round(pane.behind.height * pane.area.height)

    ShaderEffectSource {
        anchors.fill: parent
        visible: pane.blur > 0 && pane.ground < 1
        sourceItem: pane.behind
        sourceRect: Qt.rect(pane.x, pane.y, pane.width, pane.height)
        textureSize: Qt.size(Math.max(1, Math.round(pane.width / pane.shrink)), Math.max(1, Math.round(pane.height / pane.shrink)))
        smooth: true
    }
    RoundedBox {
        anchors.fill: parent
        radius: pane.corner
        color: Qt.rgba(0, 0, 0, pane.look ? pane.look.darken / 100 * pane.darkenStrength : 0)
    }
    GlassFace {
        anchors.fill: parent
        radius: pane.corner
        ground: pane.ground
        rim: pane.look && pane.look.rim ? Tokens.glassRimLit : Theme.dark ? Tokens.glassRimDarkPlain : Tokens.glassRimLightPlain
        rimWidth: 1
    }
}
