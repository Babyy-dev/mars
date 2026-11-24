pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: view

    required property var lyrics
    required property real position
    required property bool shown
    signal jumped(real seconds)
    signal marked(int index)

    readonly property var lines: lyrics.lines ?? []
    readonly property var plain: lyrics.plain ?? []
    readonly property real lead: lyrics.lead ?? 0
    property int current: -1
    readonly property real currentAt: current >= 0 && current < lines.length ? lines[current].t : -Infinity
    readonly property real nextAt: current + 1 < lines.length ? lines[current + 1].t : Infinity
    readonly property bool offLine: position + lead >= nextAt || position + lead < currentAt
    readonly property int captionSeq: lyrics.caption_seq ?? 0

    vertical: true
    open: shown

    function lineAt(seconds: real): int {
        let low = 0, high = lines.length
        while (low < high) {
            const middle = (low + high) >> 1
            if (lines[middle].t <= seconds)
                low = middle + 1
            else
                high = middle
        }
        return low - 1
    }
    function relocate(): void {
        const found = lineAt(position + lead)
        if (found !== current) {
            current = found
            place(true)
        }
    }
    function place(animate: bool): void {
        if (!shown || free.running)
            return
        const row = rows.itemAt(current)
        const target = row ? row.y + row.height / 2 - scroller.height * Tokens.lyricsAnchor : 0
        glide.to(target, animate)
    }
    function showNote(text: string): void {
        note.text = text
        if (!noteShown.visible || noteShown.leaving) {
            noteShown.visible = true
            noteShown.enter()
        }
        noteTimer.restart()
    }

    onOffLineChanged: if (offLine) Qt.callLater(relocate)
    onCaptionSeqChanged: if ((lyrics.caption ?? "") !== "") showNote(lyrics.caption)
    onLinesChanged: {
        current = lineAt(position + lead)
        place(false)
    }
    onShownChanged: if (shown) {
        free.stop()
        place(false)
    }

    Item {
        width: view.width
        height: Tokens.lyricsAbove + Tokens.lyricsHeight

        FadeEdges {
            y: Tokens.lyricsAbove
            width: parent.width
            height: Tokens.lyricsHeight
            fade: Tokens.lyricsFade

            Elastic {
                id: lyricsScroll
                anchors.fill: parent
                flickable: scroller
                Flickable {
                    id: scroller
                    width: lyricsScroll.width
                    height: lyricsScroll.height
                    contentWidth: width
                    contentHeight: column.implicitHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    onMovementStarted: {
                        glide.stop()
                        free.restart()
                    }

                    Column {
                        id: column
                        width: scroller.width
                        topPadding: Tokens.lyricsFade
                        bottomPadding: Math.round(Tokens.lyricsHeight * Tokens.lyricsRoomBelow)
                        onPositioningComplete: if (!glide.running) view.place(false)

                        Repeater {
                            id: rows
                            model: view.lines
                            LyricLine {
                                required property var modelData
                                required property int index
                                objectName: "media.line." + index
                                text: modelData.text
                                sub: modelData.sub ?? ""
                                words: modelData.words ?? []
                                current: index === view.current
                                past: index < view.current
                                now: index === view.current ? view.position : 0
                                onClicked: {
                                    free.stop()
                                    view.jumped(modelData.t)
                                }
                                onMarked: view.marked(index)
                            }
                        }
                        Repeater {
                            model: view.plain
                            Column {
                                id: plainLine
                                required property var modelData
                                x: Tokens.lyricsPlainInset
                                width: column.width - 2 * Tokens.lyricsPlainInset
                                Txt {
                                    width: parent.width
                                    text: plainLine.modelData.text
                                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                                    color: Theme.alpha(Theme.fg, Tokens.lyricsPlainAlpha)
                                }
                                Txt {
                                    visible: (plainLine.modelData.sub ?? "") !== ""
                                    width: parent.width
                                    text: plainLine.modelData.sub ?? ""
                                    size: Tokens.caption
                                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                                    color: Theme.alpha(Theme.fg, Tokens.lyricsPlainAlpha)
                                }
                            }
                        }
                    }
                }
            }
        }

        Presence {
            id: noteShown
            visible: false
            anchors.right: parent.right
            anchors.rightMargin: Tokens.lyricsNoteInset
            y: Tokens.lyricsAbove
            origin: Qt.point(1, 0)
            onGone: visible = false
            Txt { id: note; role: "caption"; num: true }
        }
    }

    Glide { id: glide; flickable: scroller }
    Timer { id: free; interval: Tokens.lyricsFreeMs }
    Timer { id: noteTimer; interval: Tokens.lyricsNoteMs; onTriggered: noteShown.leave(null) }
}
