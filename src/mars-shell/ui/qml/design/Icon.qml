pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: icon
    property string name
    property var names: null
    property bool symbolic: true
    property color color: Theme.alpha(Theme.fg, Tokens.iconAlpha)
    property int size: Tokens.iconSize
    readonly property string found: names ? IconTheme.first(names) : name
    readonly property bool missing: found === ""
    implicitWidth: size
    implicitHeight: size

    Image {
        id: image
        anchors.fill: parent
        visible: !icon.symbolic
        source: icon.found !== "" ? "image://icon/" + encodeURIComponent(icon.found) : ""
        sourceSize: Qt.size(Math.ceil(icon.size * Shell.devicePixelRatio(icon)), Math.ceil(icon.size * Shell.devicePixelRatio(icon)))
        smooth: true
        mipmap: !icon.symbolic
        asynchronous: false
    }
    ShaderEffect {
        anchors.fill: parent
        visible: icon.symbolic
        property var source: image
        property color tint: icon.color
        fragmentShader: "qrc:/shaders/tint.frag.qsb"
    }
}
