pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var catalog: catalogTopic.data
    readonly property var sounds: soundsTopic.data
    readonly property var themes: catalog.themes ?? []
    readonly property var events: catalog.events ?? []
    readonly property var alertEvents: events.filter(event => event.kind === "alert")
    readonly property var typedEvents: events.filter(event => event.kind === "typing")
    readonly property list<string> typingIds: typedEvents.map(event => event.id)
    readonly property var themeCards: themes.filter(theme => theme.sounds.some(id => !typingIds.includes(id)))
    readonly property string themeId: sounds.theme ?? ""

    function themeName(id: string): string {
        if (id === "none")
            return "None"
        return themes.find(theme => theme.id === id)?.name ?? id
    }
    function themesWith(event: string): var {
        return themes.filter(theme => theme.sounds.includes(event))
    }
    function chooseTheme(id: string): void {
        themePick.choose(id, (theme, done) => page.run("sounds.theme", { id: theme }, done))
    }
    function preview(event: string, id: string): void {
        const asked = { event: event, id: id }
        playing.run(asked, done => page.run("sounds.preview", asked, done))
    }
    function previewingFor(event: string): string {
        return playing.running && playing.about.event === event ? playing.about.id : ""
    }

    HeldPick { id: themePick; inEffect: page.themeId }
    InFlight { id: playing }

    Topic { id: catalogTopic; name: "sounds.catalog" }
    Topic { id: soundsTopic; name: "sounds" }

    RowAccordion {
        id: accordion
        box: page.scroller
    }

    component EventRows: Repeater {
        SoundEventRow {
            id: row
            required property var modelData
            readonly property string eventId: modelData.id
            title: modelData.label
            source: page.sounds.effective?.[eventId] ?? ""
            sourceName: source !== "" ? page.themeName(source) : ""
            picked: page.sounds.picks?.[eventId] ?? ""
            fallback: page.sounds.defaults?.[eventId] ?? ""
            fallbackName: fallback !== "" ? page.themeName(fallback) : ""
            themes: page.themesWith(eventId)
            fetching: (page.sounds.busy ?? []).includes(eventId)
            followsTheme: modelData.follows_theme
            previewing: page.previewingFor(eventId)
            expanded: accordion.opened === eventId
            onClicked: accordion.toggle(row, eventId)
            act: (id, done) => page.run("sounds.pick", { event: eventId, id: id === "" ? null : id }, done)
            onPlayed: id => page.preview(eventId, id)
        }
    }

    Header { text: "Themes"; first: true }
    SettingsGroup {
        ChoiceGrid {
            id: grid
            x: Tokens.settingsCardPad
            width: parent.width - 2 * Tokens.settingsCardPad
            topPadding: Tokens.settingsCardPad
            bottomPadding: Tokens.settingsCardPad
            count: page.themeCards.length
            Repeater {
                model: page.themeCards
                SoundThemeCard {
                    required property var modelData
                    width: grid.cardWidth
                    name: modelData.name
                    chosen: modelData.id === themePick.shown
                    busy: themePick.holds(modelData.id)
                    playable: modelData.sounds.includes("message")
                    previewing: page.previewingFor("message") === modelData.id
                    onPicked: page.chooseTheme(modelData.id)
                    onPlayed: page.preview("message", modelData.id)
                }
            }
        }
        Txt {
            x: Tokens.settingsCardPad
            bottomPadding: Tokens.settingsCardPad
            visible: page.themeCards.length === 0
            role: "empty"
            padding: 0
            text: "None yet"
        }
    }

    Header { text: "Alerts"; above: Tokens.groupGap; visible: page.alertEvents.length > 0 }
    SettingsGroup {
        visible: page.alertEvents.length > 0
        EventRows { model: page.alertEvents }
    }

    Header { text: "Typing"; above: Tokens.groupGap; visible: page.typedEvents.length > 0 }
    SettingsGroup {
        visible: page.typedEvents.length > 0
        EventRows { model: page.typedEvents }
    }
}
