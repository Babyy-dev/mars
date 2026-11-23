pragma ComponentBehavior: Bound
import QtQuick

Sheet {
    id: session
    name: "session"

    readonly property var actions: [
        { name: "Lock", glyph: Tokens.glyphLocked, verb: "session.lock" },
        { name: "Sleep", glyph: Tokens.glyphSleep, verb: "session.sleep" },
        { name: "Log out", glyph: Tokens.glyphLogout, verb: "session.logout" },
        { name: "Restart", glyph: Tokens.glyphRestart, verb: "session.reboot" },
        { name: "Shut down", glyph: Tokens.glyphPower, verb: "session.poweroff" },
        { name: "Activity", glyph: Tokens.glyphActivity, verb: "settings.open", args: { page: "activity" } }
    ]
    property int chosen: 0
    property string pickedVerb: ""
    property var pickedArgs: ({})

    function step(by: int): void {
        chosen = (chosen + by + actions.length) % actions.length
    }

    function pick(index: int): void {
        if (!isOpen)
            return
        pickedVerb = actions[index].verb
        pickedArgs = actions[index].args ?? {}
        close()
        afterFade.restart()
    }

    function key(event: var): void {
        const k = event.key
        const number = k - Qt.Key_1
        if (number >= 0 && number < actions.length)
            pick(number)
        else if (k === Qt.Key_Left || k === Qt.Key_H || k === Qt.Key_Backtab)
            step(-1)
        else if (k === Qt.Key_Right || k === Qt.Key_L || k === Qt.Key_Tab)
            step(1)
        else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space)
            pick(chosen)
        else
            return
        event.accepted = true
    }

    onOpening: chosen = 0
    onKeyPressed: event => key(event)

    property Timer afterFade: Timer {
        interval: Tokens.layerFadeMs
        onTriggered: Core.call(session.pickedVerb, session.pickedArgs, Core.logged(`session: ${session.pickedVerb}`))
    }

    Glass {
        padded: true

        Row {
            spacing: Tokens.pad
            Repeater {
                model: session.actions
                ChoiceTile {
                    required property var modelData
                    required property int index
                    objectName: "session.action." + index
                    glyph: modelData.glyph
                    name: modelData.name
                    chosen: index === session.chosen
                    onPicked: session.pick(index)
                    onPointed: session.chosen = index
                }
            }
        }
    }
}
