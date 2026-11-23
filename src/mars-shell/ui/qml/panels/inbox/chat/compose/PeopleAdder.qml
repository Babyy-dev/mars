pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: adder

    required property ThreadDetails details
    property var people: []
    property string said

    spacing: Tokens.chatMarkGap
    topPadding: Tokens.chatMarkGap
    bottomPadding: Tokens.pad

    function ask(): void {
        const query = search.text.trim()
        Core.call("inbox.people", { service: details.chatView.service, query: query }, (ok, answer) => {
            Core.logged("inbox: people")(ok, answer)
            if (query === search.text.trim())
                adder.people = ok ? answer : []
        })
    }
    function invite(person: var): void {
        const name = person.name || person.address
        said = `Adding ${name}…`
        details.chatView.act("change_member", { member: person.address, to: "add" }, () => {
            adder.said = `Added ${name}`
            adder.details.load()
        }, () => {
            if (adder.said.startsWith("Adding"))
                adder.said = ""
        })
        search.text = ""
        people = []
    }

    Component.onCompleted: search.focusField()
    Timer { id: asking; interval: Tokens.inboxSearchSettleMs; onTriggered: adder.ask() }

    Field {
        id: search
        objectName: "inbox.details.addPeople"
        x: Tokens.textIndent
        width: adder.width - x - Tokens.pad
        kind: "search"
        placeholder: "Search people"
        onTextChanged: {
            if (text.trim() === "")
                adder.people = []
            else
                asking.restart()
        }
        onKeyPressed: event => suggestions.steer(event)
    }
    SuggestionList {
        id: suggestions
        x: search.x
        width: search.width
        entries: adder.people.map(person => ({ title: person.name || person.address, detail: "", face: person.name || person.address }))
        onPicked: index => adder.invite(adder.people[index])
    }
    Txt {
        visible: adder.said !== ""
        x: search.x
        width: search.width
        role: "sub"
        text: adder.said
        elide: Text.ElideRight
    }
}
