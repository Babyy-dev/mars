pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: fileJobs
    name: "fileops"
    end: true
    contentReady: jobsTopic.ready

    Topic { id: jobsTopic; name: fileJobs.inUse ? "fileops.jobs" : "" }

    PanelCard {
        id: card
        JobList {
            id: list
            width: card.contentWidth
            jobs: jobsTopic
            shows: job => list.runsOrWaits(job)
        }
    }
}
