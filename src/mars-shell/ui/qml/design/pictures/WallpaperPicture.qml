pragma ComponentBehavior: Bound
import QtQuick
import QtCore

Item {
    id: picture

    required property var wallpaper
    readonly property url link: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/mars/theme/wallpaper"
    readonly property url source: (wallpaper.file ?? "") !== "" ? "file://" + wallpaper.file
        : `${link}?${encodeURIComponent(wallpaper.origin ?? "")}&${wallpaper.bytes ?? 0}&${wallpaper.strength ?? 0}`
    property list<string> colours: []
    property bool recolour: false
    property real strength: Tokens.recolourStrength
    property real radius: 0
    readonly property bool ready: shownUrl.toString() !== ""
    readonly property bool settled: ready && !fading && incoming.source.toString() === ""

    property url shownUrl
    property bool fading: false
    property bool frontIsA: true
    readonly property RecolouredPicture current: frontIsA ? slotA : slotB
    readonly property RecolouredPicture incoming: frontIsA ? slotB : slotA

    function load(): void {
        if (fading || source === shownUrl && incoming.source.toString() === "")
            return
        incoming.source = source
    }
    function arrived(slot: RecolouredPicture): void {
        if (slot !== incoming)
            return
        if (slot.status === Image.Error) {
            slot.source = ""
            return
        }
        if (slot.status !== Image.Ready)
            return
        if (slot.source !== source) {
            slot.source = source
            return
        }
        if (!ready) {
            swap()
            return
        }
        fading = true
        blend.jump(0)
        blend.target = 1
    }
    function swap(): void {
        current.source = ""
        frontIsA = !frontIsA
        shownUrl = current.source
        fading = false
        blend.jump(0)
        load()
    }

    onSourceChanged: load()
    Component.onCompleted: load()

    Spring {
        id: blend
        feel: Tokens.wallpaperFeel
        onValueChanged: if (picture.fading && value >= 1) picture.swap()
    }

    RecolouredPicture {
        id: slotA
        anchors.fill: parent
        z: picture.frontIsA ? 0 : 1
        opacity: picture.frontIsA ? 1 : blend.value
        visible: source.toString() !== "" && (picture.frontIsA ? picture.ready : picture.fading)
        radius: picture.radius
        bare: true
        shared: true
        colours: picture.colours
        recolour: picture.recolour
        strength: picture.strength
        onStatusChanged: picture.arrived(slotA)
    }
    RecolouredPicture {
        id: slotB
        anchors.fill: parent
        z: picture.frontIsA ? 1 : 0
        opacity: picture.frontIsA ? blend.value : 1
        visible: source.toString() !== "" && (picture.frontIsA ? picture.fading : picture.ready)
        radius: picture.radius
        bare: true
        shared: true
        colours: picture.colours
        recolour: picture.recolour
        strength: picture.strength
        onStatusChanged: picture.arrived(slotB)
    }
}
