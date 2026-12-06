pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property bool seen: OnScreen.shown
    readonly property var drivers: driversTopic.data
    readonly property var groups: drivers.groups ?? []
    readonly property var trial: drivers.trial ?? null
    readonly property var off: drivers.off ?? null
    readonly property string offline: drivers.online === false ? "Connect to the internet to change drivers" : ""
    readonly property var groupNames: ({ graphics: "Graphics", network: "Wi-Fi & Bluetooth", sound: "Sound", processor: "Processor" })
    readonly property string darkScreenNote: "After the restart you'll be asked to keep it. If the screen stays dark, restart once more and Mars goes back to the built-in driver."
    property bool changing: false
    property bool dismissing: false
    property bool keeping: false
    property string askedDevice
    property string askedChoice
    property string handledJob
    property var waitingAsk: null

    readonly property var jobChoice: choiceChangedBy(flow.job, groups)
    readonly property bool jobRuns: jobChoice !== null && !flow.jobEnded
    readonly property bool busy: changing || jobRuns
    readonly property string busyDevice: changing ? askedDevice : jobRuns ? jobChoice.device : ""
    readonly property string busyChoice: changing ? askedChoice : jobRuns ? jobChoice.choice : ""
    readonly property bool jobAwaitsEnd: jobChoice !== null && flow.jobEnded && flow.job.id !== handledJob

    onJobAwaitsEndChanged: if (jobAwaitsEnd) jobEnded()

    function choiceChangedBy(job: var, listed: var): var {
        if (!job.title || (job.apps ?? []).length > 0)
            return null
        for (const group of listed) {
            for (const device of group.devices ?? []) {
                const choice = (device.choices ?? []).find(choice => choice.label === job.title)
                if (choice)
                    return { device: device.id, choice: choice.id }
            }
        }
        return null
    }
    function change(device: string, choice: var, graphics: bool): void {
        showFailure("", "")
        if (flow.jobEnded)
            handledJob = flow.job.id
        changing = true
        askedDevice = device
        askedChoice = choice.id
        const installs = choice.action === "install"
        waitingAsk = { args: { device: device, choice: choice.id }, kind: installs ? "install" : "remove",
                       note: installs && graphics ? darkScreenNote : "" }
        askWhenFollowed()
    }
    function askWhenFollowed(): void {
        if (waitingAsk === null || !flow.followed)
            return
        const ask = waitingAsk
        waitingAsk = null
        flow.askWith("drivers.plan", ask.args, ask.kind, ask.note)
    }
    function goBack(): void {
        change(trial.device, { id: "builtin", action: "remove" }, true)
    }
    function keep(): void {
        keeping = true
        run("drivers.keep", {}, () => page.keeping = false)
    }
    function finish(): void {
        changing = false
        askedDevice = ""
        askedChoice = ""
        waitingAsk = null
    }
    function jobEnded(): void {
        const job = flow.job
        handledJob = job.id
        if (job.stage === "failed" && job.error?.code !== "canceled")
            showFailure("drivers.job", job.error?.msg ?? "")
        else if (job.stage === "done" && (job.outcome?.hook_errors ?? []).length > 0)
            showFailure("drivers.job", hookWords(job.outcome))
        dismissJob(job.id)
        finish()
    }
    function dismissJob(job: string): void {
        const logged = Core.logged("drivers: dismiss a finished job")
        dismissing = true
        Core.call("store.dismiss", { job: job }, (ok, reply) => {
            page.dismissing = false
            logged(ok, reply)
        })
    }
    function hookWords(outcome: var): string {
        const pacnew = outcome.pacnew ?? 0
        const kept = pacnew > 0 ? ` ${Format.count(pacnew, "new settings file", "new settings files")} saved as .pacnew.` : ""
        return `The driver changed, but a step after it failed (${outcome.hook_errors.join(", ")}).${kept}`
    }
    function offWords(): string {
        switch (off?.why) {
        case "unkept": return "Mars went back to the built-in driver because NVIDIA's driver wasn't kept after a restart."
        case "session_failed": return "Mars went back to the built-in driver because the desktop couldn't start with NVIDIA's driver."
        case "no_module": return `Mars went back to the built-in driver because NVIDIA's driver isn't built for ${off.kernel ?? "the new kernel"}.`
        case "by_hand": return "It was turned off from a terminal. mars-drivers on turns it back on."
        }
        return ""
    }

    Topic { id: driversTopic; name: page.seen ? "drivers" : "" }
    Connections {
        target: flow
        function onFollowedChanged(): void {
            page.askWhenFollowed()
        }
    }
    aside: PlanFlow {
        id: flow
        follows: page.seen || page.changing || page.dismissing
        onDropped: page.finish()
    }

    listShown: driversTopic.ready

    Gap {}
    PageNote { text: page.drivers.summary ?? "" }

    Header { text: "Trying a driver"; above: Tokens.groupGap; visible: page.trial !== null }
    SettingsGroup {
        visible: page.trial !== null
        SettingsRow {
            readonly property bool started: page.trial?.bound === true
            title: started ? "Trying NVIDIA's driver. Keep it?" : "NVIDIA's driver didn't start."
            sub: started ? "Go back returns to the built-in driver." : "Go back returns to the built-in driver. Nothing else changes."
            titleLines: 2
            trail: Component {
                Row {
                    spacing: Tokens.controlGap
                    Button {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Go back"
                        filled: true
                        enabled: !page.busy && !page.keeping
                        onClicked: page.goBack()
                    }
                    Button {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: page.trial?.bound === true
                        kind: "primary"
                        text: "Keep"
                        enabled: !page.busy && !page.keeping
                        onClicked: page.keep()
                    }
                }
            }
        }
    }

    Header { text: "NVIDIA's driver is off"; above: Tokens.groupGap; visible: page.off !== null }
    PageNote { visible: page.off !== null; text: page.offWords() }

    Repeater {
        model: page.groups.length
        Column {
            id: section
            required property int index
            readonly property var group: page.groups[index] ?? ({})
            readonly property var devices: group.devices ?? []
            width: page.contentWidth
            Header { text: page.groupNames[section.group.kind] ?? ""; above: Tokens.groupGap }
            SettingsGroup {
                Repeater {
                    model: section.devices.length
                    DriverRow {
                        required property int index
                        readonly property bool mine: page.busyDevice === (device.id ?? "")
                        device: section.devices[index] ?? ({})
                        accordion: rowAccordion
                        changing: page.busy
                        busyChoice: mine ? page.busyChoice : ""
                        job: mine && page.jobRuns ? flow.job : ({})
                        offline: page.offline
                        onChangeAsked: choice => page.change(device.id, choice, section.group.kind === "graphics")
                        onCancelAsked: Core.call("store.cancel", { job: flow.job.id }, Core.logged("drivers: cancel"))
                    }
                }
            }
        }
    }

    RowAccordion {
        id: rowAccordion
        box: page.scroller
    }
}
