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
        { key: "theme", name: "Theme", glyph: Tokens.glyphPalette, page: themePage }
    ]
    readonly property var schemes: schemesTopic.data.schemes ?? []
    readonly property string schemeId: themeTopic.data.scheme ?? ""
    readonly property var scheme: schemes.find(entry => entry.id === schemeId) ?? null

    Topic { id: themeTopic; name: "theme" }
    Topic { id: schemesTopic; name: "theme.schemes" }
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
                    current: modelData.key === app.current
                    anchors.fill: parent
                    Loader {
                        anchors.fill: parent
                        active: section.current
                        sourceComponent: section.modelData.page
                        onLoaded: app.page = item as ThemePage
                    }
                }
            }
        }
    }
}
