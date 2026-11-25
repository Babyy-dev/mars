pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: power
    name: "power"
    end: true
    contentReady: details.ready

    readonly property int cardWidth: 380
    readonly property int historyHours: 24
    readonly property int sampleEverySeconds: 120

    readonly property var batteryState: battery.data
    readonly property var modeState: mode.data
    readonly property var detailState: details.data
    readonly property var awakeState: awake.data
    readonly property bool hasBattery: !!batteryState.present
    readonly property bool hasModes: !!(modeState.profiles && modeState.profiles.length)
    property bool detailsOpen: false
    property string error: ""

    function reply(what: string): var {
        const log = Core.logged(`power: ${what}`)
        return (ok, r) => {
            log(ok, r)
            power.error = !ok && r.code === "failed" ? r.msg : ""
        }
    }
    function pickMode(id: string): void {
        if (id !== modeState.current)
            Core.call("power.mode", { name: id }, reply("mode"))
    }
    function stayAwake(on: bool, hours: int): void {
        const asked = { on: on }
        if (hours > 0)
            asked.for_s = hours * 3600
        Core.call("power.awake", asked, reply("awake"))
    }
    function setDetails(on: bool): void {
        detailsToggled = true
        detailsOpen = on
        Core.call("power.details_open", { on: on }, reply("details"))
    }

    Topic { id: battery; name: "power.battery" }
    Topic { id: mode; name: "power.mode" }
    Topic { id: awake; name: "power.awake" }
    Topic {
        id: details
        name: power.inUse ? "power.details" : ""
        onChanged: if (details.ready && power.isOpen && !power.detailsToggled) power.detailsOpen = !!details.data.open
    }
    property bool detailsToggled: false

    onOpening: {
        chargeLimit.reset()
        error = ""
        detailsToggled = false
    }
    onGone: chevronNudge.settle()

    onKeyPressed: event => {
        const n = event.key - Qt.Key_1
        if (hasModes && n >= 0 && n < modeState.profiles.length && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier))) {
            pickMode(modeState.profiles[n].id)
            event.accepted = true
        }
    }

    PanelCard {
        id: card
        cardWidth: power.cardWidth

        Item {
            width: parent.width
            height: Math.max(battGlyph.implicitHeight, battText.implicitHeight)
            Item {
                id: battGlyph
                readonly property bool showsCup: !!power.awakeState.on
                width: Math.max(Tokens.powerGlyphColumn, battFont.implicitWidth, cup.implicitWidth)
                implicitHeight: showsCup ? cup.implicitHeight : battFont.implicitHeight
                height: implicitHeight
                anchors.verticalCenter: parent.verticalCenter
                Txt {
                    id: battFont
                    visible: !battGlyph.showsCup
                    anchors.centerIn: parent
                    font.family: Tokens.fontGlyph
                    size: Tokens.powerGlyphSize
                    text: power.batteryState.panel_glyph ?? ""
                }
                CoffeeCup {
                    id: cup
                    visible: battGlyph.showsCup
                    anchors.centerIn: parent
                    size: Tokens.powerCupSize
                    steaming: true
                    level: (power.batteryState.battery ?? 0) / 100
                    color: battFont.color
                }
            }
            Column {
                id: battText
                x: battGlyph.width + Tokens.powerGlyphGap
                width: stayAwake.x - Tokens.powerRowGap - x
                anchors.verticalCenter: parent.verticalCenter
                Txt { objectName: "power.percent"; role: "display"; num: true; text: power.hasBattery ? `${power.batteryState.battery}%` : "" }
                Txt { width: parent.width; elide: Text.ElideRight; role: "meta"; text: power.hasBattery ? Format.laptopCharge(power.batteryState) : "" }
            }
            TimedPill {
                id: stayAwake
                x: parent.width - width
                anchors.verticalCenter: parent.verticalCenter
                panel: power
                tapAwayArea: card
                name: "power.awake"
                glyph: Tokens.glyphCoffee
                text: "Stay Awake"
                on: !!power.awakeState.on
                until: power.awakeState.until ?? 0
                onTip: "On: the screen stays on and the laptop won't sleep on its own"
                hourTip: hours => hours === 1 ? "Awake for an hour" : `Awake for ${hours} hours`
                alwaysTip: "Awake until you turn it off"
                onChose: hours => power.stayAwake(true, hours)
                onTurnedOff: power.stayAwake(false, 0)
            }
        }
        Item { width: 1; height: Tokens.powerSectionGap }
        CapacityBar {
            width: parent.width
            capacity: power.batteryState.battery ?? 0
            limit: power.batteryState.limit ?? 100
            color: power.batteryState.charging ? Theme.green : Tokens.batteryTone(!!power.batteryState.low, !!power.batteryState.critical)
        }

        Item {
            id: expander
            objectName: "power.expander"
            width: parent.width
            height: Tokens.powerSmallGap + Math.max(footer.implicitHeight, chevronNudge.implicitHeight)
            Txt {
                id: footer
                y: Tokens.powerSmallGap
                role: "meta"
                text: power.batteryState.footer ?? "Details"
                color: Theme.alpha(Theme.fg, expHover.hovered ? Tokens.powerHoverAlpha : Tokens.secondaryAlpha)
                Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            }
            Nudge {
                id: chevronNudge
                x: parent.width - width
                y: Tokens.powerSmallGap
                Txt { role: "minor"; font.family: Tokens.fontGlyph; text: Tokens.glyphDown }
            }
            HoverHandler { id: expHover }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: power.setDetails(!power.detailsOpen)
            }
        }
        Connections {
            target: power
            function onDetailsOpenChanged() { chevronNudge.setAngle(power.detailsOpen ? 180 : 0, power.isOpen) }
        }

        PowerDetails { panel: power; columnWidth: card.contentWidth }
        PowerModes { panel: power; columnWidth: card.contentWidth }
        PowerChargeLimit { id: chargeLimit; panel: power }
        PowerFirmware { panel: power; columnWidth: card.contentWidth }

        Footer {
            inset: 0
            topPadding: Tokens.powerRowGap
            visible: text !== ""
            tone: "danger"
            text: power.error !== "" ? power.error : (power.modeState.error ?? "")
        }
    }
}
