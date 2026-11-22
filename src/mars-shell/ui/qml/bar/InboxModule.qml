pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: reveal

    required property Topic inbox
    readonly property alias module: inboxModule
    readonly property var view: inbox.data
    readonly property int unread: view.unread ?? 0
    readonly property real newMessagePop: 0.72
    property int shownUnread: 0

    slideRight: false
    keepRoom: false
    open: !!view.on
    onUnreadChanged: {
        if (unread > shownUnread && inboxModule.Window.window && inboxModule.Window.window.visible)
            inboxModule.nudge.pop(newMessagePop)
        shownUnread = unread
    }

    BarModule {
        id: inboxModule
        status: false
        padding: 2
        iconShown: reveal.revealed
        glyph: reveal.view.glyph ?? Tokens.glyphInbox
        tooltip: reveal.view.tooltip ?? ""
        glyphColor: Theme.alpha(Theme.fg, reveal.view.state === "away" ? Tokens.awayAlpha
                                         : reveal.view.state === "quiet" ? Tokens.secondaryAlpha : 1)
        hasText: true
        textGap: 3
        text: reveal.unread ? String(reveal.unread) : ""
        leftClick: () => Shell.dispatch("toggle", "inbox")
        rightClick: () => Shell.dispatch("open", "messages")
    }
}
