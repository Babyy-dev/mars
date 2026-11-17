pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property string source
    required property string sourceName
    required property string picked
    required property string fallback
    required property string fallbackName
    required property var themes
    required property bool fetching
    property bool followsTheme: true
    property string previewing
    signal chose(string id)
    signal played(string id)

    property string waitingFor: "-"
    readonly property string shownPick: waitingFor !== "-" ? waitingFor : picked

    function choose(id: string): void {
        if (id === shownPick)
            return
        waitingFor = id
        chose(id)
    }
    function settled(): void {
        waitingFor = "-"
    }
    function playable(id: string): bool {
        return id !== "" && id !== "none"
    }

    value: sourceName
    clickable: true
    busy: waiting.shown
    leadControl: Component {
        PlayButton {
            shown: row.playable(row.source)
            busy: row.previewing === row.source
            onClicked: row.played(row.source)
        }
    }
    detail: Component {
        Column {
            SettingsRow {
                visible: row.followsTheme
                nested: true
                size: "short"
                choice: true
                title: "Default"
                value: row.fallbackName
                check: row.shownPick === ""
                clickable: true
                onClicked: row.choose("")
                leadControl: Component {
                    PlayButton {
                        shown: row.playable(row.fallback)
                        busy: row.previewing === row.fallback
                        onClicked: row.played(row.fallback)
                    }
                }
            }
            SettingsRow {
                nested: true
                size: "short"
                choice: true
                title: "None"
                check: row.shownPick === "none" || (!row.followsTheme && row.shownPick === "")
                clickable: true
                onClicked: row.choose(row.followsTheme ? "none" : "")
                leadControl: Component {
                    PlayButton { shown: false }
                }
            }
            Repeater {
                model: row.themes
                SettingsRow {
                    id: option
                    required property var modelData
                    nested: true
                    size: "short"
                    choice: true
                    title: modelData.name
                    check: row.shownPick === modelData.id
                    clickable: true
                    onClicked: row.choose(modelData.id)
                    leadControl: Component {
                        PlayButton {
                            busy: row.previewing === option.modelData.id
                            onClicked: row.played(option.modelData.id)
                        }
                    }
                }
            }
        }
    }

    Pending { id: waiting; active: row.fetching || row.waitingFor !== "-" }
}
