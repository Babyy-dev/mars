pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var link: linkTopic.data
    readonly property bool known: link.present !== undefined
    readonly property bool present: !!link.present
    readonly property var devices: link.devices ?? []
    readonly property var pairing: link.pairing ?? null
    readonly property var setup: link.setup ?? null
    readonly property bool cardOpen: pairing !== null && ((pairing.rows ?? []).length > 0 || pairing.asking !== null || pairing.ended !== "")
    property var shownPairing: ({})
    property bool askedForSetup: false
    property string error

    function call(verb: string, args: var): void {
        error = ""
        Core.call(verb, args, (ok, reply) => {
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }
    function remove(item: Item, device: var): void {
        menu.under(item, [["Remove", () => page.call("link.forget", { id: device.id }), "danger"]],
                   `Remove “${device.name}”? It has to be paired again to connect.`)
    }
    function wantSetup(): void {
        askedForSetup = true
        error = ""
        Core.call("link.setup", {}, (ok, reply) => {
            if (ok)
                return
            page.askedForSetup = false
            page.error = reply.msg ?? reply.code ?? ""
        })
    }

    onPairingChanged: if (pairing !== null) shownPairing = pairing
    onSetupChanged: if (setup !== null && setup.state !== "off") askedForSetup = false
    onVisibleChanged: if (!visible && pairing !== null) call("link.cancel", {})

    Topic { id: linkTopic; name: "link" }
    Menu { id: menu }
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
        sub: modelData.state
        subDot: modelData.via !== "" ? "on" : "off"
        trail: Component {
            Button {
                id: removeButton
                text: "Remove…"
                filled: true
                onClicked: page.remove(removeButton, phoneRow.modelData)
            }
        }
    }

    PageTitle {
        id: title
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        glyph: Tokens.glyphPhones
        text: "Phones & Tablets"
    }
    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: title.y + title.height
        width: page.contentWidth - 2 * Tokens.pad
        height: text !== "" ? implicitHeight : 0
        topPadding: Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: failure.y + failure.height
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            anchors.fill: parent
            maxHeight: height
            visible: page.known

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
        }
    }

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
