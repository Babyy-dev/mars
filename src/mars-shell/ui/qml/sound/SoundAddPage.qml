pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Sound panel
    required property SoundNames names
    name: "add"
    title: "Add Effect"

    readonly property var kinds: panel.tunedIsMic ? names.addableInput : names.addable

    function add(kind: string): void {
        const rack = panel.rack
        const limiterLast = rack.length > 0 && rack[rack.length - 1].kind === "limiter" && kind !== "limiter"
        panel.editEffects("audio.effects.insert", { path: limiterLast ? `/${rack.length - 1}` : "/-", value: { kind: kind } }, null)
        page.pages.stepBack()
    }

    ScrollBox {
        width: parent.width
        maxHeight: Math.max(page.panel.mainHeight - Tokens.navHeight, Tokens.tallPageMaxHeight)

        Footer { text: "It goes at the end, before the limiter if there is one. You can move it later." }
        Group {
            width: parent.width
            Repeater {
                model: page.kinds.length
                SettingsRow {
                    required property int index
                    readonly property string kind: page.kinds[index]
                    objectName: "sound.add." + kind
                    title: page.names.kinds[kind]
                    sub: page.names.about[kind]
                    titleLines: 1
                    clickable: true
                    onClicked: page.add(kind)
                }
            }
        }

        Header { text: "Voice Changers, Later"; visible: page.panel.tunedIsMic }
        Group {
            width: parent.width
            visible: page.panel.tunedIsMic
            Repeater {
                model: page.names.laterInput.length
                SettingsRow {
                    required property int index
                    title: page.names.laterInput[index][0]
                    sub: page.names.laterInput[index][1]
                    faded: true
                }
            }
        }
    }
}
