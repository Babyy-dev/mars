pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property bool coreConnected: Core.connected
    readonly property var region: regionTopic.data
    readonly property int matchesShown: 40
    property var zones: []
    property var locales: []

    function set(change: var, done: var): void {
        run("region.set", change, done)
    }
    function read(): void {
        if (coreConnected)
            run("region.read", {}, null)
    }
    function fetch(verb: string, keep: var): void {
        run(verb, {}, (ok, reply) => {
            if (ok)
                keep(reply)
        })
    }
    function zoneWords(): string {
        const city = region.time_zone_city ?? region.time_zone ?? ""
        return region.time_zone_offset ? `${city}, ${region.time_zone_offset}` : city
    }

    Topic { id: regionTopic; name: "region" }
    Component.onCompleted: read()
    onCoreConnectedChanged: read()

    RowAccordion {
        id: accordion
        box: page.scroller
    }

    component Chooser: Column {
        id: chooser

        required property var entries
        required property string chosen
        required property string placeholder
        required property var send
        readonly property list<string> words: search.text.toLowerCase().split(/\s+/).filter(word => word !== "")
        readonly property var matches: entries.filter(entry => words.every(word => entry.search.includes(word))).slice(0, page.matchesShown)

        width: parent ? parent.width : implicitWidth

        HeldPick { id: chooserPick; inEffect: chooser.chosen; oneAtATime: true }

        Item {
            width: chooser.width
            height: search.height + 2 * Tokens.controlGap
            Field {
                id: search
                x: Tokens.textIndent
                y: Tokens.controlGap
                width: parent.width - Tokens.textIndent - Tokens.rowInset
                kind: "search"
                placeholder: chooser.placeholder
                Component.onCompleted: focusField()
            }
        }
        Txt {
            width: chooser.width
            bottomPadding: Tokens.controlGap
            visible: chooser.entries.length > 0 && chooser.matches.length === 0
            horizontalAlignment: Text.AlignHCenter
            role: "empty"
            text: "No matches"
        }
        Repeater {
            model: chooser.matches
            SettingsRow {
                required property var modelData
                nested: true
                title: modelData.city ?? modelData.name
                sub: modelData.area ?? ""
                value: modelData.offset ?? ""
                check: chooserPick.shown === modelData.id
                busy: chooserPick.holds(modelData.id)
                clickable: true
                onClicked: chooserPick.choose(modelData.id, chooser.send)
            }
        }
    }

    Gap {}
    SettingsGroup {
        SettingsRow {
            size: "tall"
            titleStrong: true
            title: Clock.format(Format.clockPattern, Clock.minute)
            sub: `${Clock.format("%A %-d %B", Clock.minute)} · ${page.zoneWords()}`
        }
    }
    Header { text: "Time" }
    SettingsGroup {
        SettingsRow {
            title: "Set time automatically"
            sub: page.region.ntp_available ? "From time servers on the internet" : "No time service is installed"
            enabled: !!page.region.ntp_available
            trail: Component {
                Switch {
                    checked: !!page.region.ntp
                    act: (on, done) => page.set({ ntp: on }, done)
                }
            }
        }
        SettingsRow {
            id: zoneRow
            title: "Time zone"
            value: page.region.time_zone_city ?? ""
            sub: page.region.time_zone_offset ?? ""
            clickable: true
            busy: zoneRow.expanded && page.zones.length === 0
            expanded: accordion.opened === "zone"
            onClicked: {
                accordion.toggle(zoneRow, "zone")
                if (page.zones.length === 0)
                    page.fetch("region.zones", reply => page.zones = reply.zones)
            }
            detail: Component {
                Chooser {
                    entries: page.zones
                    chosen: page.region.time_zone ?? ""
                    placeholder: "Search cities"
                    send: (zone, done) => page.set({ time_zone: zone }, done)
                }
            }
        }
        SettingsRow {
            title: "24-hour clock"
            sub: "In the bar and on the lock screen"
            trail: Component {
                Switch {
                    checked: page.region.hours24 ?? true
                    act: (on, done) => page.set({ hours24: on }, done)
                }
            }
        }
    }
    Header { text: "Language" }
    SettingsGroup {
        SettingsRow {
            id: languageRow
            title: "Language"
            value: page.region.language_name ?? ""
            sub: "Takes effect at next sign-in"
            clickable: true
            busy: languageRow.expanded && page.locales.length === 0
            expanded: accordion.opened === "language"
            onClicked: {
                accordion.toggle(languageRow, "language")
                if (page.locales.length === 0)
                    page.fetch("region.locales", reply => page.locales = reply.locales)
            }
            detail: Component {
                Chooser {
                    entries: page.locales
                    chosen: page.region.language ?? ""
                    placeholder: "Search languages"
                    send: (locale, done) => page.set({ language: locale }, done)
                }
            }
        }
        SettingsRow {
            id: formatsRow
            title: "Formats"
            value: page.region.formats_name ?? ""
            sub: "Dates, numbers and money. Takes effect at next sign-in"
            clickable: true
            busy: formatsRow.expanded && page.locales.length === 0
            expanded: accordion.opened === "formats"
            onClicked: {
                accordion.toggle(formatsRow, "formats")
                if (page.locales.length === 0)
                    page.fetch("region.locales", reply => page.locales = reply.locales)
            }
            detail: Component {
                Chooser {
                    entries: page.locales
                    chosen: page.region.formats ?? ""
                    placeholder: "Search regions"
                    send: (locale, done) => page.set({ formats: locale }, done)
                }
            }
        }
    }
}
