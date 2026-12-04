pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var link: linkTopic.data
    readonly property bool known: link.present !== undefined
    readonly property bool present: !!link.present
    readonly property var devices: link.devices ?? []
    readonly property var pairing: link.pairing ?? null
    readonly property bool paired: pairing !== null && pairing.ended === "paired"
    property bool pairedFolded: false
    readonly property var livePairing: paired && pairedFolded ? null : pairing
    readonly property var setup: link.setup ?? null
    readonly property bool settingUp: setup !== null && setup.state !== "off"
    readonly property bool groupDead: present && link.group?.state === "error"
    readonly property bool pairingShown: livePairing !== null
    readonly property bool cardOpen: livePairing !== null && ((livePairing.rows ?? []).length > 0 || livePairing.asking !== null || livePairing.ended !== "")
    property var shownPairing: ({})

    function call(verb: string, args: var): void {
        run(verb, args, null)
    }
    function remove(item: Item, device: var): void {
        menu.confirm(item, "Remove", `Remove “${device.name}”? It has to be paired again to connect.`, () => page.call("link.forget", { key: device.key }))
    }
    function wantSetup(): void {
        setupAsk.choose(true, (wanted, done) => page.run("link.setup", {}, done))
    }

    onLivePairingChanged: if (livePairing !== null) shownPairing = livePairing
    onPairedChanged: {
        pairedFolded = false
        if (paired)
            pairedHold.restart()
        else
            pairedHold.stop()
    }
    onVisibleChanged: {
        if (visible)
            return
        if (pairing !== null)
            call("link.cancel", {})
    }

    Topic { id: linkTopic; name: "link" }
    HeldPick { id: setupAsk; inEffect: page.settingUp }
    RowAccordion {
        id: accordion
        box: page.scroller
    }
    aside: Menu { id: menu }
    Pending { id: opening; active: page.livePairing !== null && !page.cardOpen }
    Timer {
        id: pairedHold
        interval: Tokens.pairedHoldMs
        onTriggered: page.pairedFolded = true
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
        readonly property bool opensLinks: modelData.opens_links
        readonly property string look: away ? modelData.look ?? "" : ""
        sub: away ? Format.lookWords(look) || "Not nearby" : `Connected · ${Format.linkName(modelData.link)}`
        subDot: away ? "" : "on"
        clickable: true
        expanded: accordion.opened === modelData.key
        onClicked: accordion.toggle(phoneRow, modelData.key)
        detail: Component {
            SettingsRow {
                nested: true
                title: "Open shared links"
                sub: phoneRow.opensLinks ? "Right away" : "After you press Open in a notification"
                trail: Component {
                    Switch {
                        checked: phoneRow.opensLinks
                        act: (on, done) => page.run("link.open_links", { key: phoneRow.modelData.key, on: on }, done)
                    }
                }
            }
        }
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
        visible: !page.present
        glyph: Tokens.glyphPhones
        text: "mars-link isn't running, so phones and tablets can't connect."
    }
    SettingsGroup {
        visible: page.present && page.devices.length > 0
        Repeater {
            model: page.devices
            PhoneRow {}
        }
    }
    Txt {
        width: parent.width
        visible: page.present && page.devices.length === 0
        horizontalAlignment: Text.AlignHCenter
        role: "empty"
        text: "No phones or tablets yet"
    }
    Gap { visible: page.groupDead }
    SettingsGroup {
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
        visible: page.present
        SettingsRow {
            objectName: "link.pair"
            title: "Pair a Phone or Tablet…"
            titleColor: page.pairingShown ? Theme.alpha(Theme.accent, Tokens.disabledAlpha) : Theme.accent
            clickable: !page.pairingShown
            busy: opening.shown
            onClicked: page.call("link.pair", {})
            detail: pairingCard
            detailChevron: false
            expanded: page.cardOpen
        }
    }

    Component {
        id: pairingCard
        PhonePairing {
            pairing: page.shownPairing
            setup: page.setup
            settingUp: page.settingUp
            askedForSetup: setupAsk.holding
            onAnswered: accept => page.call("link.answer", { accept: accept })
            onCancelled: page.call("link.cancel", {})
            onNewCode: page.call("link.pair", {})
            onSetupWanted: page.wantSetup()
            onSetupNotWanted: page.call("link.setup_stop", {})
        }
    }
}
