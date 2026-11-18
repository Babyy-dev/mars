pragma ComponentBehavior: Bound
import QtQuick

ChipField {
    id: addresses

    required property string service
    property var people: []

    readonly property var namedShape: /^\s*"?([^"<]*?)"?\s*<([^>]*)>\s*$/
    readonly property var addressShape: /^[^\s@<>,"]+@[^\s@<>,"]+\.[^\s@<>,"]+$/

    labels: values.map(line => nameOf(line))
    tips: values.map(line => addressOf(line))
    faults: values.map(line => !addressShape.test(addressOf(line)))
    suggestions: people.map(person => ({ title: person.name || person.address, detail: person.name ? person.address : "",
                                         face: person.name || person.address, value: person.line }))

    function nameOf(line: string): string {
        const found = line.match(namedShape)
        return found && found[1] !== "" ? found[1] : line
    }
    function addressOf(line: string): string {
        const found = line.match(namedShape)
        return found ? found[2].trim() : line.trim()
    }
    function firstFault(): string {
        const wrong = values.find(line => !addressShape.test(addressOf(line)))
        return wrong === undefined ? "" : addressOf(wrong)
    }
    function ask(): void {
        const query = typed.trim()
        Core.call("inbox.people", { service: service, query: query }, (ok, answer) => {
            Core.logged("inbox: people")(ok, answer)
            if (query === addresses.typed.trim())
                addresses.people = ok ? answer : []
        })
    }

    onTypedChanged: {
        if (typed.trim() === "") {
            asking.stop()
            people = []
        } else {
            asking.restart()
        }
    }

    Timer { id: asking; interval: Tokens.inboxSearchSettleMs; onTriggered: addresses.ask() }
}
