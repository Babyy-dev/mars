pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: details

    required property Menu menu
    required property list<var> destinations
    property string job: ""
    property string place: ""

    readonly property Topic jobs: Topic { name: details.destinations.length > 0 ? "fileops.jobs" : "" }
    readonly property list<string> intoPlace: destinations.filter(each => each.place === details.place).map(each => each.into)
    readonly property bool ended: job !== "" && jobs.list.some(row => row.id === job && row.ended)
    onEndedChanged: if (ended && menu.overChoices === card) menu.dismiss()

    readonly property Component card: Component {
        JobList {
            width: Tokens.jobDetailsWidth
            jobs: details.jobs
            shows: row => !row.ended && (row.id === details.job || details.intoPlace.includes(row.into))
        }
    }

    function show(from: Item, job: string, place: string): void {
        details.job = job
        details.place = place
        menu.overChoices = card
        menu.under(from, [], "")
    }
}
