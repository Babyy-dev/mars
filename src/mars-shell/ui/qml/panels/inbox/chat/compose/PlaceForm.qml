pragma ComponentBehavior: Bound
import QtQuick

ComposeStrip {
    id: form

    required property ChatView chatView
    property var places: []
    property string said
    property int asking: 0

    visible: false
    closeTip: "Don't share one (Escape)"
    onClosed: close()

    function open(): void {
        query.clear()
        places = []
        said = ""
        visible = true
        query.focusField()
    }
    function close(): bool {
        if (!visible)
            return false
        asking += 1
        settle.stop()
        visible = false
        closed()
        return true
    }
    function search(): void {
        const words = query.text.trim()
        asking += 1
        const mine = asking
        places = []
        said = words.length < Tokens.placeFewestLetters ? "" : "Searching…"
        if (said === "")
            return
        Core.call("inbox.place_search", { query: words }, (ok, answer) => {
            if (mine !== form.asking)
                return
            Core.logged("inbox: place_search")(ok, answer)
            form.places = ok ? answer.places ?? [] : []
            form.said = !ok ? "Places can't be searched right now" : form.places.length ? "" : "Nothing found by that name"
        })
    }
    function send(place: var): void {
        close()
        chatView.act("send_place", { latitude: place.latitude, longitude: place.longitude, name: place.name,
                                     address: place.address }, null, null)
    }

    Timer { id: settle; interval: Tokens.placeSettleMs; onTriggered: form.search() }

    Column {
        width: parent.width
        spacing: Tokens.chatMarkGap
        Row {
            spacing: Tokens.controlGap
            Glyph { text: form.chatView.kindGlyph("location") }
            Txt {
                role: "strong"
                text: "Share a place"
            }
        }
        Field {
            id: query
            kind: "search"
            width: parent.width
            placeholder: "Search for a place"
            onEdited: settle.restart()
            onAccepted: if (form.places.length) form.send(form.places[0])
            onKeyPressed: event => {
                if (event.key === Qt.Key_Escape) {
                    form.close()
                    event.accepted = true
                }
            }
        }
        Txt {
            visible: form.said !== ""
            role: "sub"
            text: form.said
        }
        Repeater {
            model: form.places
            delegate: ListRow {
                id: place
                required property var modelData
                width: parent.width
                padX: Tokens.gap
                onClicked: form.send(modelData)
                StripWords {
                    width: parent.width
                    heading: place.modelData.name ?? ""
                    headingRole: ""
                    line: place.modelData.address ?? ""
                }
            }
        }
    }
}
