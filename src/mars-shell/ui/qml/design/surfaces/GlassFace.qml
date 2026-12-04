pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: face
    property real radius: Tokens.card
    property real ground: Tokens.glassAlpha
    property bool blurred: false
    readonly property bool showsBackdrop: blurred && ground < 1
    property real edgeAlpha: showsBackdrop && Tokens.glassEdgeFromLens ? 0 : Tokens.hairlineAlpha
    property real hairline: 1

    property size size: Qt.size(width, height)
    property color tint: Theme.alpha(Theme.bg, ground)
    property color edge: Theme.alpha(Theme.fg, edgeAlpha)
    property color light: "white"
    property real rim: Theme.dark ? Tokens.glassRimDark : Tokens.glassRimLight
    property real rimFloor: Tokens.glassRimFloor
    property real rimWidth: Tokens.glassRimWidth
    property real sheen: Theme.dark ? Tokens.glassSheenDark : Tokens.glassSheenLight
    property real sheenDepth: Tokens.glassSheenDepth
    property real shade: Theme.dark ? Tokens.glassShadeDark : Tokens.glassShadeLight
    property real shadeWidth: Tokens.glassShadeWidth
    Concentric.radius: face.radius
    fragmentShader: "qrc:/shaders/glass.frag.qsb"

    BlurArea {
        anchors.fill: parent
        radius: face.radius
        active: face.showsBackdrop
    }
}
