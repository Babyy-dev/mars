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
            width: card.contentWidth
            jobs: jobsTopic
            shows: job => !job.ended
        }
    }
}
