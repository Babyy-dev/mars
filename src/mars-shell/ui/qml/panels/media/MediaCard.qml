pragma ComponentBehavior: Bound
import QtQuick

Glass {
    id: card

    property bool following: false
    property bool open: false
    readonly property bool ready: playersTopic.ready && lyricsTopic.ready && (!hasTrack || !lyricsWanted || !["none", "loading"].includes(lyrics.state))
    readonly property var now: nowTopic.data
    readonly property var lyrics: lyricsTopic.data
    readonly property bool hasTrack: (now.title ?? "") !== ""
    readonly property bool playing: now.status === "Playing"
    readonly property bool hidden: now.hidden === true
    readonly property string cover: (now.art ?? "") !== "" ? "file://" + now.art : ""
    readonly property bool hasLyrics: ["plain", "synced", "words"].includes(lyrics.state)
    readonly property bool lyricsShown: hasLyrics && !hidden && lyricsWanted
    property bool lyricsWanted: prefs.data["media.lyrics_open"] === true
    readonly property color accent: {
        const accents = now.accent ?? {}
        const picked = Theme.dark ? accents.dark : accents.light
        return picked ? picked : Theme.fg
    }

    function act(cmd: string): void {
        if (!hidden)
            Core.call("media.control", { cmd: cmd, debounce: false }, Core.logged("media: " + cmd))
    }
    function toggleLyrics(): void {
        if (!hasLyrics)
            return
        lyricsWanted = !lyricsShown
        Core.call("ui.pref.set", { key: "media.lyrics_open", value: lyricsWanted }, Core.logged("media: lyrics open"))
    }
    function shiftLyrics(direction: int): void {
        if (hasLyrics)
            Core.call("media.shift", { by: direction }, Core.logged("media: shift"))
    }
    function stepSeek(direction: int): void {
        if (clock.known && now.seekable === true && !hidden)
            clock.seekTo(clock.position + direction * Tokens.mediaSeekStep, false)
    }
    function settle(): void {
        header.settle()
        transport.settle()
        wash.show(cover, false)
        wash.settle()
    }
    function release(): void { wash.release() }

    onCoverChanged: wash.show(cover, open)

    Topic { id: nowTopic; name: "media.now" }
    Topic { id: playersTopic; name: card.following ? "media.players" : "" }
    Topic { id: lyricsTopic; name: card.following ? "media.lyrics" : "" }
    Topic { id: wave; name: card.following && card.playing && !card.hidden ? "media.wave" : "" }
    Topic { id: prefs; name: "ui.prefs" }

    property PlayClock clock: PlayClock { source: nowTopic; following: card.following }

    objectName: "media.card"
    width: Tokens.mediaWidth
    height: stack.height + 2

    backdrop: CoverBackdrop {
        id: wash
        anchors.fill: parent
        corner: card.radius - 1
        flowing: card.following && card.hasTrack && (card.playing || card.hidden)
    }

    Item {
        id: stack
        x: Tokens.pad
        width: card.width - 2 * Tokens.pad - 2
        height: card.hasTrack ? player.implicitHeight : empty.implicitHeight

        Fade {
            current: !card.hasTrack
            width: parent.width
            Column {
                id: empty
                width: parent.width
                topPadding: Tokens.pad
                bottomPadding: Tokens.mediaBottomPad

                Txt {
                    width: parent.width
                    role: "empty"
                    horizontalAlignment: Text.AlignHCenter
                    text: "Nothing playing"
                }
            }
        }

        Fade {
            current: card.hasTrack
            width: parent.width
            Column {
                id: player
                width: parent.width
                topPadding: Tokens.pad
                bottomPadding: Tokens.mediaBottomPad

            TrackHeader {
                id: header
                width: parent.width
                now: card.now
                cover: card.cover
                playing: card.playing || card.hidden
                moving: card.following && card.playing
            }
            LyricsView {
                width: parent.width
                lyrics: card.lyrics
                position: card.clock.position
                shown: card.lyricsShown
                onJumped: seconds => card.clock.seekTo(seconds, false)
                onMarked: index => Core.call("media.mark_line", { index: index }, Core.logged("media: mark line"))
            }
            Timeline {
                x: Tokens.mediaLowerInset
                width: parent.width - 2 * Tokens.mediaLowerInset
                visible: card.clock.known && !card.hidden
                clock: card.clock
                canSeek: card.now.seekable === true && (card.now.can ?? {}).seek === true
                accent: card.accent
                levels: wave.value ?? []
                hearing: card.playing
            }
            Transport {
                id: transport
                x: Tokens.mediaLowerInset
                width: parent.width - 2 * Tokens.mediaLowerInset
                can: card.now.can ?? {}
                playing: card.playing || card.hidden
                reachable: !card.hidden
                hasLyrics: card.hasLyrics && !card.hidden
                lyricsShown: card.lyricsShown
                lyricsTip: card.lyrics.tooltip ?? ""
                onActed: cmd => card.act(cmd)
                onLyricsToggled: card.toggleLyrics()
            }
            PlayerTabs {
                width: parent.width
                players: playersTopic.list
                onPicked: id => Core.call("media.pick", { player: id }, Core.logged("media: pick"))
            }
        }
        }
    }
}
