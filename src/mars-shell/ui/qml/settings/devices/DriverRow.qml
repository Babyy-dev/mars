pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: deviceRow

    required property var device
    required property RowAccordion accordion
    property string busyChoice
    property bool changing: false
    property var job: ({})
    property string offline
    signal changeAsked(var choice)
    signal cancelAsked()

    readonly property var choices: device.choices ?? []
    readonly property list<string> tags: deviceTags()
    readonly property var actionWords: ({ use: "Use", install: "Install", remove: "Remove" })

    function waitsToBeChosen(choice: var): bool {
        return choice.recommended === true && !choice.installed && !choice.unavailable
    }
    function choiceTags(choice: var): list<string> {
        const tags = []
        if (choice.in_use)
            tags.push("In use")
        else if (waitsToBeChosen(choice))
            tags.push("Recommended")
        if (choice.restart === "to_use")
            tags.push("Restart to use")
        else if (choice.restart === "to_finish")
            tags.push("Restart to finish")
        if (choice.part_of_mars)
            tags.push("Part of Mars")
        return tags
    }
    function deviceTags(): list<string> {
        const tags = []
        if (choices.some(choice => deviceRow.waitsToBeChosen(choice)))
            tags.push("Recommended")
        const waiting = choices.find(choice => choice.restart !== "none")
        if (waiting)
            tags.push(waiting.restart === "to_use" ? "Restart to use" : "Restart to finish")
        return tags
    }
    function blockedWords(choice: var): string {
        if (choice.unavailable)
            return choice.unavailable
        return choice.action === "install" ? offline : ""
    }

    component Tags: Row {
        id: tagRow
        required property list<string> tags
        spacing: Tokens.controlGap
        Repeater {
            model: tagRow.tags
            Chip {
                required property string modelData
                text: modelData
            }
        }
    }

    title: device.name ?? ""
    titleLines: 2
    sub: device.driver ?? ""
    clickable: choices.length > 0
    expanded: accordion.opened === device.id
    onClicked: accordion.toggle(deviceRow, device.id)
    titleTrail: tags.length > 0 ? deviceTagsComponent : null
    below: (device.note ?? "") !== "" ? noteComponent : null
    detail: choices.length > 0 ? choicesComponent : null

    Component {
        id: deviceTagsComponent
        Tags { tags: deviceRow.tags }
    }
    Component {
        id: noteComponent
        RowNote {
            text: deviceRow.device.note ?? ""
        }
    }
    Component {
        id: choicesComponent
        Column {
            Repeater {
                model: deviceRow.choices.length
                SettingsRow {
                    id: choiceRow
                    required property int index
                    readonly property var choice: deviceRow.choices[index] ?? ({})
                    readonly property list<string> tags: deviceRow.choiceTags(choice)
                    readonly property bool working: deviceRow.busyChoice === (choice.id ?? "")
                    readonly property string stage: working ? Format.storeStage(deviceRow.job) : ""
                    nested: true
                    title: choice.label ?? ""
                    titleLines: 2
                    sub: stage !== "" ? stage : choice.unavailable ? choice.unavailable : choice.why ?? ""
                    faded: !!choice.unavailable
                    fadeTrail: false
                    titleTrail: tags.length > 0 ? choiceTagsComponent : null
                    below: (choice.warn ?? "") !== "" ? warnComponent : null
                    trail: choice.action ? actionComponent : null

                    Component {
                        id: choiceTagsComponent
                        Tags { tags: choiceRow.tags }
                    }
                    Component {
                        id: warnComponent
                        RowNote {
                            tone: "attention"
                            text: choiceRow.choice.warn ?? ""
                        }
                    }
                    Component {
                        id: actionComponent
                        ProgressButton {
                            label: deviceRow.actionWords[choiceRow.choice.action] ?? ""
                            primary: choiceRow.choice.recommended === true && choiceRow.choice.action === "install"
                            busy: choiceRow.working
                            progress: choiceRow.working && deviceRow.job.fraction !== null && deviceRow.job.fraction !== undefined ? deviceRow.job.fraction : -1
                            cancellable: choiceRow.working && deviceRow.job.cancellable === true
                            blocked: deviceRow.changing && !choiceRow.working ? "Another driver change is under way" : deviceRow.blockedWords(choiceRow.choice)
                            onClicked: deviceRow.changeAsked(choiceRow.choice)
                            onCancelled: deviceRow.cancelAsked()
                        }
                    }
                }
            }
        }
    }
}
