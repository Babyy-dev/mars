pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: media
    name: "media"
    corner: Qt.point(0.5, 0)
    contentReady: nowCard.ready

    onOpening: nowCard.settle()
    onGone: nowCard.release()

    onKeyPressed: event => {
        const keys = {
            [Qt.Key_Space]: () => nowCard.act("play-pause"),
            [Qt.Key_L]: () => nowCard.toggleLyrics(),
            [Qt.Key_BracketLeft]: () => nowCard.shiftLyrics(-1),
            [Qt.Key_BracketRight]: () => nowCard.shiftLyrics(1),
            [Qt.Key_Left]: () => nowCard.stepSeek(-1),
            [Qt.Key_Right]: () => nowCard.stepSeek(1)
        }
        const handle = keys[event.key]
        if (handle) {
            handle()
            event.accepted = true
        }
    }

    readonly property var throwing: windowsTopic.data.throw ?? ({})

    property Topic windowsTopic: Topic { name: media.inUse ? "windows" : "" }

    property Detach detach: Detach {
        popover: media
        throwable: !!media.throwing.on && !!media.throwing.installed
        carry: media.throwing.carry_seconds ?? 0
    }

    property Timer idleOffBar: Timer {
        interval: Tokens.mediaIdleOffBarMs
        running: media.isOpen && media.detach.floating && !nowCard.hasTrack
        onTriggered: media.close()
    }

    MediaCard {
        id: nowCard
        following: media.inUse
        open: media.isOpen
    }
}
