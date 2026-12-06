pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var idle: idleTopic.data
    readonly property list<string> steps: ["dim", "lock", "screen_off", "sleep"]
    readonly property list<int> durations: [60, 120, 180, 300, 600, 900, 1800, 3600]

    function set(change: var, then: var): void {
        run("idle.set", change, then)
    }
    function spoken(seconds: int): string {
        if (seconds === 0)
            return "Never"
        if (seconds % 3600 === 0)
            return `${seconds / 3600} h`
        const minutes = Math.floor(seconds / 60)
        const rest = seconds % 60
        if (minutes === 0)
            return `${rest} s`
        return rest === 0 ? `${minutes} min` : `${minutes} min ${rest} s`
    }
    function earliest(step: string): int {
        const before = steps.slice(0, steps.indexOf(step)).map(earlier => page.idle[earlier] ?? 0)
        return Math.max(0, ...before)
    }
    function offered(step: string, chosen: int): var {
        const floor = earliest(step)
        const times = durations.filter(seconds => seconds >= floor)
        if (chosen > 0 && !times.includes(chosen))
            times.push(chosen)
        times.sort((a, b) => a - b)
        return times.map(seconds => [spoken(seconds), seconds]).concat([["Never", 0]])
    }
    function changeFor(step: string, seconds: int): var {
        const change = {}
        change[step] = seconds
        if (seconds === 0)
            return change
        for (const later of steps.slice(steps.indexOf(step) + 1)) {
            const after = page.idle[later] ?? 0
            if (after > 0 && after < seconds)
                change[later] = seconds
        }
        return change
    }

    Topic { id: idleTopic; name: "idle" }
    aside: Menu { id: menu }

    component StepRow: SettingsRow {
        id: stepRow
        required property string key
        readonly property HeldPick stepPick: HeldPick { inEffect: page.idle[stepRow.key] }
        pickMenu: menu
        pickOptions: page.offered(stepRow.key, stepRow.stepPick.shown ?? 0)
        pickChosen: stepRow.stepPick.shown
        onPickMade: seconds => stepRow.stepPick.choose(seconds, (picked, done) => page.set(page.changeFor(stepRow.key, picked), done))
    }

    component BatteryRow: SettingsRow {
        id: batteryRow
        required property string key
        readonly property HeldPick levelPick: HeldPick { inEffect: page.idle.battery?.[batteryRow.key] }
        pickMenu: menu
        pickOptions: (page.idle.battery?.choices?.[batteryRow.key] ?? []).map(level => [level === 0 ? "Off" : `${level}%`, level])
        pickChosen: levelPick.shown
        onPickMade: level => batteryRow.levelPick.choose(level, (picked, done) => {
            const change = {}
            change[batteryRow.key] = picked
            page.set({ battery: change }, done)
        })
    }

    SettingsGroup {
        StepRow {
            key: "dim"
            title: "Turn screen dim after"
            sub: "The steps after it skip while something plays"
        }
        StepRow {
            key: "lock"
            title: "Lock after"
            sub: "No sooner than the screen dims"
        }
        StepRow {
            key: "screen_off"
            title: "Turn screen off after"
            sub: "No sooner than it locks"
        }
        StepRow {
            key: "sleep"
            title: "Sleep after"
            sub: page.idle.virtual_machine && page.idle.sleep === 0 ? "Never by default in a virtual machine" : "No sooner than the screen turns off"
        }
    }

    Header { text: "Lid" }
    SettingsGroup {
        SettingsRow {
            title: "When the lid closes"
            sub: "With no other screen connected"
            trail: Component {
                PillRow {
                    choices: [{ key: "sleep", name: "Sleep" }, { key: "lock", name: "Lock" }, { key: "nothing", name: "Do nothing" }]
                    chosen: page.idle.lid ?? ""
                    act: (key, done) => page.set({ lid: key }, done)
                }
            }
        }
    }

    Header { text: "Battery"; visible: !!page.idle.battery }
    SettingsGroup {
        visible: !!page.idle.battery
        BatteryRow {
            key: "warn_at"
            title: "Warn at"
            sub: "A notice and a sound; at 10% it warns again. Devices show low here too"
        }
        BatteryRow {
            key: "saver_below"
            title: "Save power below"
            sub: "Low power mode, dimmer screen and keyboard"
        }
    }

    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Lock the screen"
            trail: Component {
                Button {
                    text: "Lock now"
                    filled: true
                    onClicked: page.run("session.lock", {}, null)
                }
            }
        }
    }
}
