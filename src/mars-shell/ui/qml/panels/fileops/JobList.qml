pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: list

    required property Topic jobs
    required property var shows
    readonly property int count: jobs.list.filter(job => list.shows(job)).length

    Txt {
        visible: list.count === 0
        width: list.width
        role: "empty"
        text: "Nothing is being copied"
    }
    Group {
        visible: list.count > 0
        width: list.width
        Repeater {
            model: list.jobs.rows
            JobRow {
                required property var row
                job: row
                visible: list.shows(row)
            }
        }
    }
}
