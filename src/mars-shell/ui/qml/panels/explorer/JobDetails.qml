pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: details

    required property Menu menu
    required property ExplorerJobs jobs
    property string job: ""
    property string place: ""

    readonly property list<string> intoPlace: jobs.destinations.filter(each => each.place === details.place).map(each => each.into)
    readonly property bool gone: job !== "" && !jobs.shown(job)
    onGoneChanged: if (gone && menu.overChoices === card) menu.dismiss()

    readonly property Component card: Component {
        JobList {
            id: list
            width: Tokens.jobDetailsWidth
            jobs: details.jobs.followed
            shows: row => list.runsOrWaits(row) && (row.id === details.job || !row.ended && details.intoPlace.includes(row.into))
        }
    }

    function show(from: Item, job: string, place: string): void {
        details.job = job
        details.place = place
        menu.overChoices = card
        menu.under(from, [], "")
    }
}
