pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: flight

    property var about: undefined
    property bool running: false
    property int runId: 0

    function run(subject: var, send: var): void {
        if (running && subject === about)
            return
        about = subject
        running = true
        const mine = ++runId
        send((ok, reply) => flight.landed(mine))
    }
    function landed(mine: int): void {
        if (mine === runId)
            running = false
    }
    function runsFor(subject: var): bool {
        return running && about === subject
    }
}
