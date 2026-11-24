pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var link: linkTopic.data
    readonly property bool known: link.present !== undefined
    readonly property bool present: !!link.present
    readonly property var devices: link.devices ?? []
    readonly property var pairing: link.pairing ?? null
    readonly property var setup: link.setup ?? null
    readonly property bool groupDead: present && link.group?.state === "error"
    readonly property bool cardOpen: pairing !== null && ((pairing.rows ?? []).length > 0 || pairing.asking !== null || pairing.ended !== "")
    property var shownPairing: ({})
    property bool askedForSetup: false

    function call(verb: string, args: var): void {
        run(verb, args, null)
    }
    function remove(item: Item, device: var): void {
        menu.confirm(item, "Remove", `Remove “${device.name}”? It has to be paired again to connect.`, () => page.call("link.forget", { key: device.key }))
    }
    function wantSetup(): void {
        askedForSetup = true
        run("link.setup", {}, ok => {
            if (!ok)
                page.askedForSetup = false
        })
    }

    onPairingChanged: if (pairing !== null) shownPairing = pairing
    onSetupChanged: if (setup !== null && setup.state !== "off") askedForSetup = false
    onVisibleChanged: if (!visible && pairing !== null) call("link.cancel", {})

    Topic { id: linkTopic; name: "link" }
    aside: Menu { id: menu }
    Pending { id: opening; active: page.pairing !== null && !page.cardOpen }
    Timer {
        interval: Tokens.pairedHoldMs
        running: page.pairing !== null && page.pairing.ended === "paired"
        onTriggered: page.call("link.cancel", {})
    }

    component PhoneRow: SettingsRow {
        id: phoneRow
        required property var modelData
        objectName: "link.device." + modelData.name
        size: "tall"
        lead: Tokens.glyphPhone
        title: modelData.name
        titleLines: 2
        readonly property bool away: modelData.link === ""
        readonly property string look: away ? modelData.look ?? "" : ""
        sub: away ? Format.lookWords(look) || "Not nearby" : `Connected · ${Format.linkName(modelData.link)}`
        subDot: away ? "" : "on"
        trail: Component {
            Row {
                spacing: Tokens.controlGap
                GlyphButton {
                    objectName: "link.look." + phoneRow.modelData.name
                    anchors.verticalCenter: parent.verticalCenter
                    visible: phoneRow.away
                    filled: true
                    glyph: Tokens.glyphRefresh
                    turning: phoneRow.look === "looking"
                    tip: "Look again"
                    onClicked: page.call("link.look", { key: phoneRow.modelData.key })
                }
                Button {
                    id: removeButton
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Remove…"
                    filled: true
                    onClicked: page.remove(removeButton, phoneRow.modelData)
                }
            }
        }
    }

    listShown: page.known

    Gap {}
    EmptyState {
        x: page.inset
        width: page.contentWidth
        visible: !page.present
        glyph: Tokens.glyphPhones
        text: "mars-link isn't running, so phones and tablets can't connect."
    }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.present && page.devices.length > 0
        Repeater {
            model: page.devices
            PhoneRow {}
        }
    }
    Txt {
        x: page.inset
        width: page.contentWidth
        visible: page.present && page.devices.length === 0
        horizontalAlignment: Text.AlignHCenter
        role: "empty"
        text: "No phones or tablets yet"
    }
    Gap { visible: page.groupDead }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.groupDead
        SettingsRow {
            objectName: "link.group"
            lead: Tokens.glyphWifi
            title: "Direct Wi-Fi link is off"
            sub: page.link.group?.detail ?? ""
            subTone: "attention"
        }
    }
    Gap { visible: page.present }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.present
        SettingsRow {
            objectName: "link.pair"
            title: "Pair a Phone or Tablet…"
            titleColor: page.pairing === null ? Theme.accent : Theme.alpha(Theme.accent, Tokens.disabledAlpha)
            clickable: page.pairing === null
            busy: opening.shown
            onClicked: page.call("link.pair", {})
            detail: pairingCard
            detailChevron: false
            expanded: page.cardOpen
        }
    }
    Gap { height: Tokens.settingsPaneBottom }

    Component {
        id: pairingCard
        PhonePairing {
            pairing: page.shownPairing
            setup: page.setup
            askedForSetup: page.askedForSetup
            onAnswered: accept => page.call("link.answer", { accept: accept })
            onCancelled: page.call("link.cancel", {})
            onNewCode: page.call("link.pair", {})
            onSetupWanted: page.wantSetup()
            onSetupNotWanted: page.call("link.setup_stop", {})
        }
    }
}
