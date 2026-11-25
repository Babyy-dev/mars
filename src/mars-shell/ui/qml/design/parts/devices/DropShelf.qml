pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: shelf

    property var devices: []
    property real iconLeft: 0
    property real iconWidth: 0
    property string sendingKey: ""
    property real progress: 0
    property bool finished: false
    property point pointer: Qt.point(0, 0)
    property bool pointed: false
    property string phase: "gone"
    property string overKey: ""
    readonly property bool holdsDrag: overKey !== ""
    readonly property alias shape: card
    property real leftOpen: 1
    readonly property bool live: phase === "hold" || phase === "after"
    signal chosen(string key, DragEvent drop)
    signal settled()
    signal gone()

    readonly property real tileSide: 150
    readonly property real tileGap: 6
    readonly property real foldHeight: 46
    readonly property real foldPad: 14
    readonly property real markSlot: 30
    readonly property real markGap: 12
    readonly property real markWidth: 32
    readonly property real markHeight: 24
    readonly property real markDrop: 10
    readonly property real foldedScale: 0.5
    readonly property real overOpen: 1.2
    readonly property real hotFrom: 0.85
    readonly property int holdMs: 2000
    readonly property real farPx: 560
    readonly property real nearPx: 40
    readonly property int sendingMs: 1500
    readonly property int sentMs: 700

    readonly property int count: devices.length
    readonly property real fullWidth: 2 * Tokens.pad + count * tileSide + (count - 1) * tileGap
    readonly property real fullHeight: 2 * Tokens.pad + tileSide
    readonly property real foldWidth: 2 * foldPad + count * markSlot + (count - 1) * markGap
    readonly property real centreX: iconWidth > 0 ? iconLeft + iconWidth / 2 : width - Tokens.gap - fullWidth / 2
    readonly property real cardTop: Tokens.barHeight + Tokens.gap
    readonly property rect fullRect: Qt.rect(leftFor(fullWidth), cardTop, fullWidth, fullHeight)
    readonly property rect iconRect: Qt.rect(iconWidth > 0 ? iconLeft : centreX, 0, iconWidth, Tokens.barHeight)
    readonly property real opened: open.value
    readonly property real openShare: Tokens.unit(opened)
    readonly property real cardWidth: foldWidth + (fullWidth - foldWidth) * opened
    readonly property real cardHeight: foldHeight + (fullHeight - foldHeight) * opened
    readonly property real nearness: pointed ? 1 - smoothstep(nearPx, farPx, Math.min(distance(fullRect, pointer), distance(iconRect, pointer))) : 0
    readonly property bool takesHot: live && opened > hotFrom && !presence.leaving

    function leftFor(cardSpan: real): real {
        return Math.max(Tokens.gap, Math.min(centreX - cardSpan / 2, width - Tokens.gap - cardSpan))
    }
    function smoothstep(from: real, to: real, at: real): real {
        const t = Tokens.unit((at - from) / (to - from))
        return t * t * (3 - 2 * t)
    }
    function distance(area: rect, at: point): real {
        const dx = Math.max(area.x - at.x, 0, at.x - area.x - area.width)
        const dy = Math.max(area.y - at.y, 0, at.y - area.y - area.height)
        return Math.hypot(dx, dy)
    }
    function enter(): void {
        phase = "hold"
        open.jump(1)
        presence.clearHome()
        presence.enter()
        hold.restart()
    }
    function send(key: string): void {
        hold.stop()
        phase = "sending"
        sendingKey = key
        sendingLimit.restart()
    }
    function leave(): void {
        hold.stop()
        sendingLimit.stop()
        sent.stop()
        leftOpen = open.value
        phase = "leaving"
        if (opened < 0.5)
            presence.setHome(0, 0)
        presence.leave()
    }

    Spring {
        id: open
        feel: open.target > open.value ? Feels.track : Feels.glide
        target: shelf.phase === "after" ? shelf.nearness : shelf.phase === "leaving" ? shelf.leftOpen : 1
    }
    Timer { id: hold; interval: shelf.holdMs; onTriggered: shelf.phase = "after" }
    Timer { id: sendingLimit; interval: shelf.sendingMs; onTriggered: if (!sent.running) shelf.settled() }
    Timer { id: sent; interval: shelf.sentMs; onTriggered: shelf.settled() }

    Presence {
        id: presence
        x: shelf.fullRect.x
        y: shelf.fullRect.y
        width: shelf.fullWidth
        height: shelf.fullHeight
        lift: Tokens.lift
        origin: Qt.point(Tokens.unit((shelf.centreX - shelf.fullRect.x) / Math.max(1, shelf.fullWidth)), 0)
        onGone: {
            shelf.phase = "gone"
            shelf.gone()
        }

        Glass {
            id: card
            x: shelf.leftFor(shelf.cardWidth) - shelf.fullRect.x
            width: shelf.cardWidth
            height: shelf.cardHeight
            corner: shelf.foldHeight / 2 + (Tokens.card - shelf.foldHeight / 2) * shelf.openShare
            backdrop: Item {
                anchors.fill: parent
                clip: true

                Row {
                    x: shelf.centreX - shelf.leftFor(shelf.cardWidth) - shelf.foldWidth / 2
                    height: shelf.foldHeight
                    width: shelf.foldWidth
                    leftPadding: shelf.foldPad
                    spacing: shelf.markGap
                    opacity: 1 - shelf.smoothstep(0.04, 0.38, shelf.opened)
                    visible: opacity > 0
                    transform: Translate { y: shelf.markDrop * shelf.opened }

                    Repeater {
                        model: shelf.devices
                        Item {
                            required property var modelData
                            width: shelf.markSlot
                            height: shelf.foldHeight
                            DeviceOutline {
                                anchors.centerIn: parent
                                width: shelf.markWidth
                                height: shelf.markHeight
                                mark: true
                                screen: parent.modelData.screen ?? null
                            }
                        }
                    }
                }

                Row {
                    readonly property real foldedX: shelf.centreX - shelf.leftFor(shelf.cardWidth) - shelf.fullWidth / 2
                    readonly property real openX: shelf.fullRect.x - shelf.leftFor(shelf.cardWidth)
                    x: foldedX + (openX - foldedX) * shelf.openShare
                    width: shelf.fullWidth
                    padding: Tokens.pad
                    spacing: shelf.tileGap
                    transformOrigin: Item.Top
                    scale: shelf.foldedScale + (1 - shelf.foldedScale) * Math.min(shelf.opened, shelf.overOpen)
                    opacity: shelf.smoothstep(0.4, 0.92, shelf.opened)
                    visible: opacity > 0

                    Repeater {
                        model: shelf.devices
                        Item {
                            id: slot
                            required property var modelData
                            readonly property bool sending: shelf.sendingKey === modelData.key
                            width: shelf.tileSide
                            height: shelf.tileSide

                            SendTile {
                                anchors.fill: parent
                                name: slot.modelData.name
                                screen: slot.modelData.screen ?? null
                                face: slot.modelData.face ?? null
                                hot: target.containsDrag && shelf.takesHot
                                sending: slot.sending
                                progress: slot.sending ? shelf.progress : 0
                                finished: slot.sending && shelf.finished
                                onLandedChanged: if (landed) sent.restart()
                            }
                            DropArea {
                                id: target
                                anchors.fill: parent
                                onEntered: shelf.overKey = slot.modelData.key
                                onExited: if (shelf.overKey === slot.modelData.key) shelf.overKey = ""
                                onDropped: drop => {
                                    if (shelf.live)
                                        shelf.chosen(slot.modelData.key, drop)
                                    else
                                        drop.accepted = false
                                    shelf.overKey = ""
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
