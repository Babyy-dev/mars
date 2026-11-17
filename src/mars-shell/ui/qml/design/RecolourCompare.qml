pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: compare

    required property url source
    property list<string> colours: []
    property real strength: Tokens.recolourStrength
    property string before
    property string after
    property alias split: divider.split

    readonly property real aspect: picture.natural.width > 0 ? picture.natural.width / picture.natural.height : Tokens.wallpaperAspect
    readonly property real pictureWidth: Math.min(width, Tokens.compareMaxHeight * aspect)

    implicitHeight: pictureWidth / aspect

    RecolouredPicture {
        id: picture
        x: (compare.width - width) / 2
        width: compare.pictureWidth
        height: compare.height
        source: compare.source
        colours: compare.colours
        recolour: true
        strength: compare.strength
        fit: true
        from: divider.width > 0 ? divider.splitX / divider.width : compare.split
        radius: Tokens.control
    }

    CompareDivider {
        id: divider
        x: picture.x
        width: picture.width
        height: compare.height
        visible: picture.status === Image.Ready
        before: compare.before
        after: compare.after
    }
}
