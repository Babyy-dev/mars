pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picture

    property url source
    property bool load: true
    property list<string> colours: []
    property bool recolour: false
    property real strength: Tokens.recolourStrength
    property real from: 0
    property real radius: Tokens.control
    property bool fit: false
    property bool bare: false
    property bool shared: false
    readonly property int status: image.status
    readonly property size natural: Qt.size(image.implicitWidth, image.implicitHeight)
    readonly property real ratio: Shell.devicePixelRatio(picture)
    readonly property real coverScale: natural.width > 0 && natural.height > 0 ? Math.max(width / natural.width, height / natural.height) : 0
    readonly property size shown: fit || coverScale <= 0 ? Qt.size(1, 1)
        : Qt.size(width / (natural.width * coverScale), height / (natural.height * coverScale))

    RoundedBox {
        anchors.fill: parent
        radius: picture.radius
        visible: !picture.bare && image.status !== Image.Ready
        color: Theme.alpha(Theme.fg, Tokens.fill)
    }
    Image {
        id: image
        visible: false
        source: picture.load ? picture.source : ""
        sourceSize: Qt.size(Math.ceil(picture.width * picture.ratio), picture.fit ? 0 : Math.ceil(picture.height * picture.ratio))
        fillMode: picture.fit ? Image.PreserveAspectFit : Image.PreserveAspectCrop
        cache: picture.shared
        asynchronous: true
        smooth: true
    }
    RecolourEffect {
        anchors.fill: parent
        visible: image.status === Image.Ready
        source: image
        colours: picture.colours
        strength: picture.recolour && picture.colours.length ? picture.strength : 0
        from: picture.from
        radius: picture.radius
        cropOrigin: Qt.point((1 - picture.shown.width) / 2, (1 - picture.shown.height) / 2)
        cropSize: picture.shown
    }
}
