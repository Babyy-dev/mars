pragma ComponentBehavior: Bound
import QtQuick

Grid {
    id: grid

    required property var pictures
    required property int shownCount
    required property list<string> colours
    required property var recolours
    required property list<string> favourites
    required property real strength
    required property string current
    required property InFlight pictureTry
    required property ScrollBox box
    property var listed: []
    signal picked(var picture)
    signal favourited(var picture, bool on)

    columns: Math.max(1, Math.floor((width + Tokens.wallpaperGap) / (Tokens.wallpaperThumbMin + Tokens.wallpaperGap)))
    spacing: Tokens.wallpaperGap
    topPadding: Tokens.settingsCardPad
    bottomPadding: Tokens.settingsCardPad
    readonly property real tileWidth: (width - (columns - 1) * spacing) / columns
    readonly property real tileHeight: Math.round(tileWidth / Tokens.wallpaperAspect)

    function fill(): void {
        const end = Math.min(shownCount, listed.length)
        for (let i = shown.count; i < end; ++i)
            shown.append({ pictureUrl: listed[i].url })
    }
    function refill(): void {
        shown.clear()
        listed = pictures
        fill()
    }
    onPicturesChanged: refill()
    onShownCountChanged: shownCount < shown.count ? refill() : fill()

    ListModel { id: shown }
    CoreReplies { id: thumbs; verb: "wallpaper.thumb" }

    Repeater {
        model: shown
        WallpaperTile {
            id: tile
            required property int index
            required property string pictureUrl
            readonly property var picture: grid.listed[index]
            AskWhenNear {
                id: thumb
                box: grid.box
                item: tile
                ahead: Tokens.wallpaperSeenAhead
                from: thumbs
                args: ({ url: tile.pictureUrl })
            }
            onLostChanged: if (lost) thumb.lost()
            onReadyChanged: if (ready) thumb.loaded()
            width: grid.tileWidth
            height: grid.tileHeight
            source: thumb.reply ? "file://" + thumb.reply.path : ""
            colours: grid.colours
            recolour: grid.recolours(picture)
            favourable: true
            favourite: grid.favourites.indexOf(pictureUrl) >= 0
            onFavourited: on => grid.favourited(picture, on)
            strength: grid.strength
            name: picture.name
            chosen: picture.origin === grid.current
            busy: grid.pictureTry.runsFor(pictureUrl)
            onPicked: grid.picked(picture)
        }
    }
}
