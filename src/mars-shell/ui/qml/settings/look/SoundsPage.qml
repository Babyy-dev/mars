pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var catalog: catalogTopic.data
    readonly property var sounds: soundsTopic.data
    readonly property var themes: catalog.themes ?? []
    readonly property list<string> events: catalog.events ?? []
    readonly property list<string> typingEvents: ["x-mars-key", "x-mars-click"]
    readonly property list<string> alertEvents: events.filter(event => !typingEvents.includes(event))
    readonly property list<string> typedEvents: events.filter(event => typingEvents.includes(event))
    readonly property var themeCards: themes.filter(theme => theme.sounds.some(event => !typingEvents.includes(event)))
    readonly property string themeId: sounds.theme ?? ""
    readonly property var labels: ({
        "message": "Notification",
        "message-new-instant": "Message",
        "dialog-warning": "Urgent",
        "phone-incoming-call": "Call",
        "alarm-clock-elapsed": "Timer",
        "audio-volume-change": "Volume",
        "screen-capture": "Screenshot",
        "power-plug": "Plugged in",
        "power-unplug": "Unplugged",
        "battery-low": "Low battery",
        "device-added": "Connected",
        "device-removed": "Removed",
        "complete": "Done",
        "bell": "Bell",
        "desktop-login": "Login",
        "x-mars-key": "Keys",
        "x-mars-click": "Clicks"
    })
    property string pendingTheme
    property var previewing: ({})

    function themeName(id: string): string {
        if (id === "none")
            return "None"
        return themes.find(theme => theme.id === id)?.name ?? id
    }
    function themesWith(event: string): var {
        return themes.filter(theme => theme.sounds.includes(event))
    }
    function chooseTheme(id: string): void {
        if (id === themeId)
            return
        pendingTheme = id
        run("sounds.theme", { id: id }, () => page.pendingTheme = "")
    }
    function pick(row: SoundEventRow, event: string, id: string): void {
        run("sounds.pick", { event: event, id: id === "" ? null : id }, () => row.settled())
    }
    function preview(event: string, id: string): void {
        const asked = { event: event, id: id }
        previewing = asked
        run("sounds.preview", asked, () => {
            if (page.previewing === asked)
                page.previewing = {}
        })
    }
    function previewingFor(event: string): string {
        return previewing.event === event ? previewing.id : ""
    }

    Topic { id: catalogTopic; name: "sounds.catalog" }
    Topic { id: soundsTopic; name: "sounds" }

    RowAccordion {
        id: accordion
        box: page.scroller
    }

    component EventRows: Repeater {
        SoundEventRow {
            id: row
            required property string modelData
            title: page.labels[modelData] ?? modelData
            source: page.sounds.effective?.[modelData] ?? ""
            sourceName: source !== "" ? page.themeName(source) : ""
            picked: page.sounds.picks?.[modelData] ?? ""
            fallback: page.sounds.defaults?.[modelData] ?? ""
            fallbackName: fallback !== "" ? page.themeName(fallback) : ""
            themes: page.themesWith(modelData)
            fetching: (page.sounds.busy ?? []).includes(modelData)
            followsTheme: !page.typingEvents.includes(modelData)
            previewing: page.previewingFor(modelData)
            expanded: accordion.opened === modelData
            onClicked: accordion.toggle(row, modelData)
            onChose: id => page.pick(row, modelData, id)
            onPlayed: id => page.preview(modelData, id)
        }
    }

    Header { x: page.inset; width: page.contentWidth; text: "Themes"; first: true }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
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
                    chosen: modelData.id === (page.pendingTheme !== "" ? page.pendingTheme : page.themeId)
                    busy: modelData.id === page.pendingTheme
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

    Header { x: page.inset; width: page.contentWidth; text: "Alerts"; above: Tokens.groupGap; visible: page.alertEvents.length > 0 }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.alertEvents.length > 0
        EventRows { model: page.alertEvents }
    }

    Header { x: page.inset; width: page.contentWidth; text: "Typing"; above: Tokens.groupGap; visible: page.typedEvents.length > 0 }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.typedEvents.length > 0
        EventRows { model: page.typedEvents }
    }
    Gap { height: Tokens.settingsPaneBottom }
}
