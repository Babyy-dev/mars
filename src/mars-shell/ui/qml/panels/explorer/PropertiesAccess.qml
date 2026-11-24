pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: access

    required property var item
    required property bool folder
    required property string window
    property string started: ""
    property string problem: ""
    readonly property bool mine: item?.mine ?? false
    readonly property var people: [{ key: "owner", name: "Owner" }, { key: "group", name: "Group" }, { key: "other", name: "Others" }]
    readonly property var levels: [{ key: "write", name: "Read & write" }, { key: "read", name: "Read" }, { key: "none", name: "None" }]
    readonly property bool runnable: item?.runnable ?? false
    signal changed()

    function levelOf(who: string): string { return item?.access?.[who] ?? "" }
    function nameOf(who: string): string { return levels.find(level => level.key === levelOf(who))?.name ?? "Write only" }
    function heldBy(who: string): string {
        if (who === "owner")
            return item?.owner.name ?? `${item?.owner.uid}`
        return who === "group" ? item?.group.name ?? `${item?.group.gid}` : "Everyone else"
    }
    function change(args: var, done: var): void {
        problem = ""
        Core.call("props.permissions", Object.assign({ paths: [item.path] }, args), (ok, reply) => {
            if (!ok)
                access.problem = Format.failure(reply)
            access.changed()
            if (done)
                done(ok, reply)
        })
    }
    function applyInside(): void {
        started = ""
        problem = ""
        Core.call("fileops.permissions", { paths: [item.path], recursive: item.access, window: window }, (ok, reply) => {
            if (ok)
                access.started = `Changing everything inside “${Format.baseName(access.item.path)}”`
            else
                access.problem = Format.failure(reply)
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
                readonly property string who: modelData.key
                size: "tall"
                title: modelData.name
                sub: access.heldBy(who)
                value: access.mine ? "" : access.nameOf(who)
                trail: access.mine ? choices : null
                Component {
                    id: choices
                    PillRow {
                        choices: access.levels
                        chosen: access.levelOf(person.who)
                        onPicked: key => access.change({ set: { who: person.who, level: key } }, null)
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
                    act: (on, done) => access.change({ runnable: on }, done)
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
