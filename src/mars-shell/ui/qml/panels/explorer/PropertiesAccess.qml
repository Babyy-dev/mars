pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: access

    required property var item
    required property bool folder
    required property string window
    property string started: ""
    property string problem: ""
    readonly property string mode: item?.mode ?? "0000"
    readonly property bool mine: item?.mine ?? false
    readonly property var people: [["owner", 0, "Owner"], ["group", 1, "Group"], ["other", 2, "Others"]]
    readonly property var levels: [{ key: "write", name: "Read & write" }, { key: "read", name: "Read" }, { key: "none", name: "None" }]
    readonly property bool runnable: [0, 1, 2].some(who => (digitOf(who) & 1) === 1)
    signal changed()

    function digitOf(who: int): int { return parseInt(mode.charAt(1 + who), 8) }
    function levelOf(who: int): string {
        const bits = digitOf(who) & 6
        return bits === 6 ? "write" : bits === 4 ? "read" : bits === 0 ? "none" : ""
    }
    function nameOf(who: int): string { return levels.find(level => level.key === levelOf(who))?.name ?? "Write only" }
    function heldBy(who: int): string {
        if (who === 0)
            return item?.owner.name ?? `${item?.owner.uid}`
        return who === 1 ? item?.group.name ?? `${item?.group.gid}` : "Everyone else"
    }
    function change(args: var, done: var): void {
        problem = ""
        Core.call("props.permissions", Object.assign({ paths: [item.path] }, args), (ok, reply) => {
            if (!ok)
                access.problem = reply.msg ?? reply.code ?? ""
            access.changed()
            if (done)
                done(ok, reply)
        })
    }
    function setLevel(who: string, level: string): void {
        const read = level !== "none"
        const set = { who: who, read: read, write: level === "write" }
        change({ set: folder ? Object.assign(set, { execute: read }) : set }, null)
    }
    function setRunnable(on: bool, done: var): void {
        const digits = [0, 1, 2].map(who => {
            const digit = digitOf(who)
            return on ? (who === 0 || digit & 4 ? digit | 1 : digit) : digit & 6
        })
        change({ mode: "0" + digits.join("") }, done)
    }
    function insideModes(): var {
        const files = [0, 1, 2].map(who => ({ write: 6, read: 4 })[levelOf(who)] ?? 0)
        return { files_mode: "0" + files.join(""), folders_mode: "0" + files.map(digit => digit === 0 ? 0 : digit | 1).join("") }
    }
    function applyInside(): void {
        started = ""
        problem = ""
        Core.call("fileops.permissions", { paths: [item.path], recursive: insideModes(), window: window }, (ok, reply) => {
            if (ok)
                access.started = `Changing everything inside “${Format.baseName(access.item.path)}”`
            else
                access.problem = reply.msg ?? reply.code ?? ""
        })
    }

    Header { text: "Access" }
    Group {
        width: parent.width
        Repeater {
            model: access.people
            SettingsRow {
                id: person
                required property var modelData
                readonly property int who: modelData[1]
                size: "tall"
                title: modelData[2]
                sub: access.heldBy(who)
                value: access.mine ? "" : access.nameOf(who)
                trail: access.mine ? choices : null
                Component {
                    id: choices
                    PillRow {
                        choices: access.levels
                        chosen: access.levelOf(person.who)
                        onPicked: key => access.setLevel(person.modelData[0], key)
                    }
                }
            }
        }
        SettingsRow {
            visible: !access.folder
            size: "tall"
            title: "Allow running as a program"
            value: access.mine ? "" : access.runnable ? "Yes" : "No"
            trail: access.mine ? runSwitch : null
            Component {
                id: runSwitch
                Switch {
                    checked: access.runnable
                    act: (on, done) => access.setRunnable(on, done)
                }
            }
        }
        SettingsRow {
            visible: access.folder && access.mine
            size: "tall"
            title: "Apply to everything inside"
            sub: access.started !== "" ? access.started : "Every file and folder inside gets these choices"
            trail: Component {
                Button {
                    filled: true
                    text: "Apply"
                    onClicked: access.applyInside()
                }
            }
        }
    }
    Footer {
        visible: !access.mine || access.problem !== ""
        tone: access.problem !== "" ? "danger" : ""
        text: access.problem !== "" ? access.problem : "Only the owner can change these."
    }
}
