pragma ComponentBehavior: Bound
import QtQuick

ProgressButton {
    id: appButton

    required property var row
    signal installAsked(string id)

    readonly property var job: jobTopic.data
    readonly property bool joined: (job.apps ?? []).includes(row.id) && !["done", "failed", "canceled"].includes(job.stage)
    readonly property bool installed: row.state === "installed" || row.state === "update"
    readonly property bool openable: installed && (row.desktop ?? "") !== ""
    readonly property string stageLine: joined ? stageWords() : ""
    readonly property string failure: job.stage === "failed" && job.error?.code !== "canceled" && (job.apps ?? []).includes(row.id)
                                      ? job.error?.msg ?? "" : ""
    readonly property string note: stageLine !== "" ? stageLine : failure

    function stageWords(): string {
        const step = appButton.job.step
        switch (appButton.job.stage) {
        case "waiting_lock": return "Waiting for another install to finish"
        case "waiting_other": return "Another package manager is running"
        case "auth": return "Waiting for your password"
        case "plan": return "Getting ready"
        case "download": return appButton.job.bytes_total > 0 ? `Downloading · ${Format.bytesOf(appButton.job.bytes_done, appButton.job.bytes_total)}` : "Downloading"
        case "build": return step ? `Building ${step.package} · ${step.n} of ${step.of}` : "Building"
        case "install": return "Installing"
        case "remove": return "Removing"
        case "elsewhere": return "Busy in another Store window"
        }
        return ""
    }

    visible: openable || row.state === "available" || busy
    label: installed ? "Open" : "Install"
    busy: joined || row.state === "working" || planWait.shown
    progress: joined && job.fraction !== null && job.fraction !== undefined ? job.fraction : -1
    cancellable: joined && job.cancellable === true
    blocked: !installed && storeTopic.data.online === false ? "Can't install while offline" : ""
    onClicked: {
        if (StorePlanning.id !== "")
            return
        if (openable)
            Launch.call("spawn.app", { desktop_id: row.desktop }, Core.logged("store: open an app"))
        else
            installAsked(row.id)
    }
    onCancelled: Core.call("store.cancel", { job: job.id }, Core.logged("store: cancel"))

    Pending { id: planWait; active: StorePlanning.id === appButton.row.id }
    Topic { id: jobTopic; name: "store.job" }
    Topic { id: storeTopic; name: "store" }
}
