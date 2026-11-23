pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: app
    name: "settings"
    title: "Settings"
    implicitWidth: Tokens.settingsWidth
    implicitHeight: Tokens.settingsHeight
    shown: true
    onClosed: Qt.quit()

    property string current: "theme"
    property ThemePage page: null
    readonly property bool trying: page !== null && page.trying
    readonly property var sections: [
        { key: "theme", name: "Theme", glyph: Tokens.glyphPalette, heading: "Look & Feel", page: themePage },
        { key: "fonts", name: "Fonts", glyph: Tokens.glyphFont, heading: "Look & Feel", page: fontsPage },
        { key: "sounds", name: "Sounds", glyph: Tokens.glyphSound, heading: "Look & Feel", page: soundsPage },
        { key: "windows", name: "Windows", glyph: Tokens.glyphWindows, heading: "Look & Feel", page: windowsPage },
        { key: "apps", name: "Apps", glyph: Tokens.glyphApps, heading: "Look & Feel", page: appsPage },
        { key: "arrangement", name: "Arrangement", glyph: Tokens.glyphArrangement, heading: "Devices", page: arrangementPage },
        { key: "camera", name: "Camera", glyph: Tokens.glyphCamera, heading: "Devices", page: cameraPage },
        { key: "phones", name: "Phones & Tablets", glyph: Tokens.glyphPhones, heading: "Devices", page: phonesPage },
        { key: "activity", name: "Activity", glyph: Tokens.glyphActivity, heading: "System", page: activityPage },
        { key: "game", name: "Play", glyph: Tokens.glyphGame, heading: "System", page: gamePage },
        { key: "shortcuts", name: "Shortcuts", glyph: Tokens.glyphKeyboard, heading: "Learn", page: shortcutsPage },
        { key: "commands", name: "Commands", glyph: Tokens.glyphTerminal, heading: "Learn", page: commandsPage }
    ]
    readonly property var schemes: schemesTopic.data.schemes ?? []
    readonly property string schemeId: themeTopic.data.scheme ?? ""
    readonly property var scheme: schemes.find(entry => entry.id === schemeId) ?? null

    Topic { id: themeTopic; name: "theme" }
    Topic { id: schemesTopic; name: "theme.schemes" }
    Topic {
        name: "settings.page"
        onChanged: {
            const key = data.page ?? ""
            if (app.sections.some(section => section.key === key))
                app.current = key
        }
    }
    Topic {
        name: "settings.events"
        onEvent: name => {
            if (name === "settings.raise")
                app.raise()
            else if (name === "settings.close")
                Qt.quit()
        }
    }

    Component {
        id: themePage
        ThemePage {
            theme: themeTopic.data
            schemes: app.schemes
            recolourCollections: schemesTopic.data.recolour ?? []
        }
    }

    Component {
        id: fontsPage
        FontsPage {}
    }

    Component {
        id: soundsPage
        SoundsPage {}
    }

    Component {
        id: windowsPage
        WindowsPage {}
    }

    Component {
        id: appsPage
        AppsPage {}
    }

    Component {
        id: cameraPage
        CameraPage {}
    }

    Component {
        id: arrangementPage
        ArrangementPage {}
    }

    Component {
        id: phonesPage
        PhonesPage {}
    }

    Component {
        id: activityPage
        ActivityPage {}
    }

    Component {
        id: gamePage
        GamePage {}
    }

    Component {
        id: shortcutsPage
        ShortcutsPage {}
    }

    Component {
        id: commandsPage
        CommandsPage {}
    }

    FocusScope {
        width: app.width
        height: app.height
        focus: true
        Keys.onEscapePressed: app.trying ? app.page.revert() : Qt.quit()

        SettingsSide {
            id: side
            width: Tokens.settingsSide
            height: parent.height
            sections: app.sections
            current: app.current
            schemeName: app.scheme ? app.scheme.name : ""
            lively: app.active
            onPicked: key => app.current = key
        }

        Item {
            x: side.width
            width: parent.width - x
            height: parent.height
            SaveBar {
                z: 1
                x: (parent.width - width) / 2
                y: parent.height - height - Tokens.saveBarBelow
                shown: app.trying
                busy: app.page !== null && app.page.saving
                onSaved: app.page.save()
                onCancelled: app.page.revert()
            }
            Repeater {
                model: app.sections
                Fade {
                    id: section
                    required property var modelData
                    property bool visited: false
                    current: modelData.key === app.current
                    onCurrentChanged: visited = visited || current
                    Component.onCompleted: visited = current
                    anchors.fill: parent
                    Loader {
                        anchors.fill: parent
                        active: section.visited
                        sourceComponent: section.modelData.page
                        onLoaded: {
                            const titled = item as SettingsPage
                            if (titled) {
                                titled.title = section.modelData.name
                                titled.glyph = section.modelData.glyph
                            }
                            const theme = item as ThemePage
                            if (theme)
                                app.page = theme
                        }
                    }
                }
            }
        }
    }
}
