pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: reveal

    required property Topic summary
    required property Topic sessions
    readonly property alias module: claudeModule
    readonly property real gapBefore: 2
    readonly property int clawdSize: 13

    open: (summary.data.count ?? 0) > 0
    keepRoom: false
    slideRight: true

    function jumpToTop(): void {
        const first = sessions.rows ? sessions.rows.get(0) : null
        if (!first || !first.id)
            return
        Core.call("claude.jump", { id: first.id }, (ok, data) => {
            if (ok && data && data.found)
                Core.call("claude.mark_seen", { ids: [first.id] })
        })
    }

    Item {
        width: claudeModule.width + reveal.gapBefore
        height: claudeModule.height
        BarModule {
            id: claudeModule
            x: reveal.gapBefore
            status: false
            padding: 4
            iconShown: reveal.revealed
            icon: Component {
                Clawd {
                    id: clawd
                    size: reveal.clawdSize
                    mode: reveal.summary.data.state ?? "quiet"
                    color: mode === "needs" ? Tokens.clawdColour
                         : mode === "working" ? Theme.fg
                         : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
                    property real asked: reveal.summary.data.asked ?? 0
                    property real questions: reveal.summary.data.questions ?? 0
                    property real _asked: asked
                    property real _questions: questions
                    onAskedChanged: {
                        if (asked > _asked)
                            questions > _questions ? wave() : hop()
                        _asked = asked
                        _questions = questions
                    }
                }
            }
            tooltip: reveal.summary.data.tooltip ?? ""
            leftClick: () => Shell.dispatch("toggle", "claude")
            rightClick: () => reveal.jumpToTop()
            onEntered: Shell.setShown("claude.tooltip", true)
            onExited: Shell.setShown("claude.tooltip", false)
        }
    }
}
