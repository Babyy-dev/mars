pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: access

    required property var item
    required property bool folder
    required property string window
    required property ConfirmDialog confirm
    required property var inside
    property string started: ""
    property string ended: ""
    property string problem: ""
    readonly property bool mine: item?.mine ?? false
    readonly property var people: [{ key: "owner", name: "Owner" }, { key: "group", name: "Group" }, { key: "other", name: "Others" }]
    readonly property var levels: [{ key: "write", name: "Read & write" }, { key: "read", name: "Read" }, { key: "none", name: "None" }]
    readonly property bool runnable: item?.runnable ?? false
    readonly property Topic jobs: Topic {
        id: jobTopic
        name: access.started !== "" ? "fileops.jobs" : ""
        onListChanged: access.follow(jobTopic.list)
    }
    readonly property var job: started !== "" ? jobTopic.list.find(row => row.id === started) ?? null : null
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
    function askToApply(): void {
        const counted = inside.done ? (inside.files ?? 0) + (inside.folders ?? 0) : -1
        const what = counted >= 0 ? Format.count(counted, "item", "items") : "everything"
        confirm.ask(`Change access for ${what} inside “${Format.nameIn(item.path)}”?`,
                    "Every file and folder inside gets the access chosen above. Programs keep their permission to run.",
                    "Change", () => access.applyInside())
    }
    function applyInside(): void {
        ended = ""
        problem = ""
        Core.call("fileops.permissions", { paths: [item.path], recursive: item.access, window: window }, (ok, reply) => {
            if (ok)
                access.started = reply.job
            else
                access.problem = Format.failure(reply)
        })
    }
    function follow(rows: list<var>): void {
        const row = rows.find(entry => entry.id === started)
        if (!row?.ended)
            return
        ended = endText(row)
        started = ""
        changed()
    }
    function endText(row: var): string {
        const refused = row.problems.length + (row.problems_more ?? 0)
        const ending = row.phase === "done" ? `Applied to ${Format.count(row.items_done, "item", "items")}` : "Stopped before the end"
        return refused > 0 ? `${ending}; ${Format.count(refused, "item", "items")} couldn't be changed` : ending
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
                        act: (key, done) => access.change({ set: { who: person.who, level: key } }, done)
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
            sub: access.ended !== "" ? access.ended : "Every file and folder inside gets these choices"
            trail: Component {
                Button {
                    filled: true
                    enabled: access.started === ""
                    text: "Apply…"
                    onClicked: access.askToApply()
                }
            }
        }
        Loader {
            width: parent.width
            active: access.job !== null && !access.job.ended
            visible: active
            sourceComponent: JobRow { job: access.job }
        }
    }
    Footer {
        visible: !access.mine || access.problem !== ""
        tone: access.problem !== "" ? "danger" : ""
        text: access.problem !== "" ? access.problem : "Only the owner can change these."
    }
}
