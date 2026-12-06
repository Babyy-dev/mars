pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: popup
    name: "claude-popup"
    layer: LayerSurface.Overlay
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    keyboard: LayerSurface.KeyboardNone
    exclusiveZone: Tokens.overlaysBar
    marginTop: Tokens.barHeight
    implicitHeight: card.height + Tokens.gap + Tokens.shadowPackedRoom[2]

    readonly property bool coreHasIt: Core.catalog.indexOf("claude.popup") >= 0

    readonly property var p: pop.data
    readonly property var ids: p.rows ?? []
    readonly property var rows: ids.map(id => sessions.list.find(s => s.id === id)).filter(s => !!s)
    readonly property bool up: rows.length > 0
    property string missed: ""

    function go(s: var): void {
        Core.call("claude.jump", { id: s.id }, (ok, r) => {
            Core.logged("claude-popup: jump")(ok, r)
            if (ok && !r.found) {
                popup.missed = s.id
                missedTimer.restart()
            }
        })
    }
    function later(): void {
        Core.call("claude.later", {}, Core.logged("claude-popup: later"))
    }
    function place(): void {
        const span = Shell.iconSpan(screenName, "claude")
        if (!span.width) {
            presence.x = span.end ? popup.width - Tokens.gap - card.width : Tokens.gap
            presence.origin = Qt.point(span.end ? 1 : 0, 0)
            return
        }
        const x = Math.max(Tokens.gap, Math.min(Math.round(span.left + span.width / 2 - card.width / 2), Math.round(span.screen - card.width - Tokens.gap)))
        presence.x = x
        presence.origin = Qt.point(Math.min(1, Math.max(0, (span.aim - x) / card.width)), 0)
    }

    property int seen: Tokens.noSeq
    onUpChanged: {
        if (up) {
            shown = true
            place()
            presence.enter()
            waveTimer.restart()
        } else if (shown) {
            waveTimer.stop()
            presence.leave(() => { if (!popup.up) popup.shown = false })
        }
    }
    onIdsChanged: {
        if (up && (p.seq ?? 0) !== seen && seen !== Tokens.noSeq && !waveTimer.running)
            clawd.wave()
        seen = p.seq ?? 0
    }
    function takeClicksOnCard(): void {
        if (shown)
            setInputItems([presence])
    }
    onShownChanged: Qt.callLater(takeClicksOnCard)

    Timer { id: waveTimer; interval: Tokens.waveAfterMs; onTriggered: clawd.wave() }
    Timer { id: missedTimer; interval: Tokens.windowMissedMs; onTriggered: popup.missed = "" }
    Topic { id: pop; name: popup.coreHasIt ? "claude.popup" : "" }
    Topic { id: sessions; name: popup.coreHasIt && popup.ids.length ? "claude.sessions" : "" }

    Presence {
        id: presence
        y: Tokens.gap
        lift: Tokens.lift
        origin: Qt.point(0, 0)
        width: implicitWidth
        height: implicitHeight
        onWidthChanged: Qt.callLater(popup.takeClicksOnCard)
        onHeightChanged: Qt.callLater(popup.takeClicksOnCard)
        onXChanged: Qt.callLater(popup.takeClicksOnCard)
        PanelCard {
            id: card
            packed: true
            cardWidth: Tokens.popupWidth
            ClawdHero {
                id: clawd
                compact: true
                mode: "needs"
                summary: popup.p.summary ?? ""
            }
                Group {
                    width: parent.width
                    Repeater {
                        model: popup.rows
                        SettingsRow {
                            required property var modelData
                            size: "tall"
                            indent: true
                            iconNames: modelData.icons ?? null
                            title: modelData.title ?? ""
                            sub: popup.missed === modelData.id ? "Its window wasn't found" : (modelData.short ?? "")
                            subTone: "attention"
                            clickable: true
                            onClicked: popup.go(modelData)
                        }
                    }
                }
                ActionPills {
                    width: parent.width
                    PillButton { text: "Later"; tip: "Clawd stays orange until it's answered"; onClicked: popup.later() }
                    PillButton { text: "Open"; onClicked: if (popup.rows.length) popup.go(popup.rows[0]) }
                }
        }
    }
}
