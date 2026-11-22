pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: claude
    name: "claude"
    end: false
    contentReady: sessions.ready

    readonly property var summaryData: summary.data
    readonly property var sessionList: sessions.list
    property string missed: ""

    function jumpTo(session: var): void {
        Core.call("claude.jump", { id: session.id }, (ok, r) => {
            if (ok && r.found) {
                Core.call("claude.mark_seen", { ids: [session.id] }, claude.reply("mark_seen"))
                claude.close()
                return
            }
            claude.reply("jump")(ok, r)
            if (ok) {
                claude.missed = session.id
                missedTimer.restart()
            }
        })
    }
    function reply(what: string): var { return Core.logged(`claude: ${what}`) }
    function markSeen(ids: var): void {
        Core.call("claude.mark_seen", { ids: ids }, reply("mark_seen"))
    }

    onKeyPressed: event => {
        let position = -1
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
            position = 0
        else if (event.key >= Qt.Key_1 && event.key <= Qt.Key_9)
            position = event.key - Qt.Key_1
        else
            return
        if (position < sessionList.length)
            jumpTo(sessionList[position])
        event.accepted = true
    }
    onOpening: {
        missed = ""
        sessionScroll.toTop()
    }

    property int seenAsked: 0
    property int seenQuestions: 0
    onSummaryDataChanged: {
        const asked = summaryData.asked ?? 0, questions = summaryData.questions ?? 0
        if (isOpen && asked > seenAsked)
            questions > seenQuestions ? hero.wave() : hero.hop()
        seenAsked = asked
        seenQuestions = questions
    }

    Timer { id: missedTimer; interval: Tokens.windowMissedMs; onTriggered: claude.missed = "" }
    Topic { id: summary; name: "claude.summary" }
    Topic { id: sessions; name: claude.inUse ? "claude.sessions" : "" }

    PanelCard {
        id: card

        ClawdHero {
            id: hero
            lively: true
            mode: claude.summaryData.state ?? "quiet"
            summary: claude.summaryData.summary ?? ""
            trail: claude.summaryData.unseen ? clearButton : null
            Component {
                id: clearButton
                Button {
                    id: clear
                    objectName: "claude.clear"
                    kind: "plain"
                    text: "Clear"
                    onClicked: claude.markSeen(claude.sessionList.filter(s => s.unseen).map(s => s.id))
                    HoverHandler { onHoveredChanged: hovered ? Tip.hover(clear, "Mark the finished ones as seen") : Tip.leave(clear) }
                }
            }
        }

        Grow {
            width: parent.width
            ScrollBox {
                id: sessionScroll
                width: parent.width
                maxHeight: Tokens.sessionsListMax
                Group {
                    width: parent.width
                    visible: claude.sessionList.length > 0
                    Repeater {
                        model: claude.sessionList
                        SettingsRow {
                            id: row
                            required property var modelData
                            required property int index
                            objectName: "claude.session." + index
                            size: "tall"
                            indent: true
                            iconNames: modelData.icons ?? null
                            title: modelData.title ?? ""
                            sub: claude.missed === modelData.id ? "Its window wasn't found" : (modelData.sub ?? "")
                            subTone: modelData.needs_you ? "attention" : ""
                            tip: modelData.prompt ?? ""
                            clickable: true
                            onClicked: claude.jumpTo(modelData)
                            readonly property int workingIndex: claude.sessionList.slice(0, index).filter(s => s.working).length
                            subLead: modelData.working ? workingMark : null
                            Component {
                                id: workingMark
                                WorkingMark { place: row.workingIndex }
                            }
                            trail: modelData.badge ? badge : null
                            Component {
                                id: badge
                                Badge {
                                    attention: true
                                    glyph: row.modelData.badge
                                    HoverHandler { onHoveredChanged: hovered ? Tip.hover(parent, row.modelData.badge_tip ?? "") : Tip.leave(parent) }
                                }
                            }
                            TapHandler {
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                acceptedButtons: Qt.RightButton
                                enabled: !!row.modelData.unseen
                                onTapped: claude.markSeen([row.modelData.id])
                            }
                        }
                    }
                }
                EmptyState {
                    visible: claude.sessionList.length === 0
                    text: "No sessions running"
                    picture: Component {
                        Clawd {
                            size: Tokens.clawdVacant
                            lively: true
                            headroom: Tokens.clawdHeadroom
                            mode: "sleeping"
                            color: Theme.alpha(Theme.fg, Tokens.quietAlpha)
                        }
                    }
                }
            }
        }

        Item { width: 1; height: Tokens.gap }
        Group {
            width: parent.width
            SettingsRow {
                title: "Keep working with the lid closed"
                lead: Tokens.glyphLaptop
                sub: claude.summaryData.lid_awake ? "On · sleeps once Claude is done" : "Only for the next close"
                trail: Component {
                    Switch {
                        objectName: "claude.lid"
                        checked: !!claude.summaryData.lid_awake
                        act: (on, done) => Core.call("claude.lid_awake", { on: on }, (ok, r) => { claude.reply("lid_awake")(ok, r); done(ok, r) })
                    }
                }
            }
        }
    }
}
