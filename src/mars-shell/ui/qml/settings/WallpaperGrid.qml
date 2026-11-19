pragma ComponentBehavior: Bound
import QtQuick

Grid {
    id: grid

    required property var pictures
    required property int shownCount
    required property var thumbs
    required property list<string> colours
    required property var recolours
    required property list<string> favourites
    required property real strength
    required property string current
    required property real viewTop
    required property real viewBottom
    required property var originOf
    signal seen(string url)
    signal lost(string url)
    signal loaded(string url)
    signal picked(var picture)
    signal favourited(var picture, bool on)
    signal seeAgain()

    columns: Math.max(1, Math.floor((width + Tokens.wallpaperGap) / (Tokens.wallpaperThumbMin + Tokens.wallpaperGap)))
    spacing: Tokens.wallpaperGap
    topPadding: Tokens.settingsCardPad
    bottomPadding: Tokens.settingsCardPad
    readonly property real tileWidth: (width - (columns - 1) * spacing) / columns
    readonly property real tileHeight: Math.round(tileWidth / Tokens.wallpaperAspect)

    function fill(): void {
        const end = Math.min(shownCount, pictures.length)
        for (let i = shown.count; i < end; ++i)
            shown.append({ pictureUrl: pictures[i].url, pictureName: pictures[i].name ?? "", pictureRepo: pictures[i].repo ?? "",
                           thumb: thumbs[pictures[i].url] ?? "" })
    }
    function showThumb(url: string, path: string): void {
        for (let i = 0; i < shown.count; ++i) {
            if (shown.get(i).pictureUrl === url)
                shown.setProperty(i, "thumb", path)
        }
    }
    function refill(): void {
        shown.clear()
        fill()
    }
    onPicturesChanged: refill()
    onShownCountChanged: shownCount < shown.count ? refill() : fill()

    ListModel { id: shown }

    Repeater {
        model: shown
        WallpaperTile {
            id: tile
            required property string pictureUrl
            required property string pictureName
            required property string pictureRepo
            readonly property var picture: ({ url: pictureUrl, name: pictureName, repo: pictureRepo })
            readonly property bool inView: y < grid.viewBottom + Tokens.wallpaperSeenAhead && y + height > grid.viewTop - Tokens.wallpaperSeenAhead
            required property string thumb
            onInViewChanged: if (inView) grid.seen(pictureUrl)
            onLostChanged: if (lost) grid.lost(pictureUrl)
            onReadyChanged: if (ready) grid.loaded(pictureUrl)
            Component.onCompleted: if (inView) grid.seen(pictureUrl)
            Connections {
                target: grid
                function onSeeAgain() {
                    if (tile.inView && tile.thumb === "")
                        grid.seen(tile.pictureUrl)
                }
            }
            width: grid.tileWidth
            height: grid.tileHeight
            source: thumb === "" ? "" : "file://" + thumb
            colours: grid.colours
            recolour: grid.recolours(picture)
            favourable: true
            favourite: grid.favourites.indexOf(pictureUrl) >= 0
            onFavourited: on => grid.favourited(picture, on)
            strength: grid.strength
            name: pictureName
            chosen: grid.originOf(picture) === grid.current
            onPicked: grid.picked(picture)
        }
    }
}
