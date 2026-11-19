pragma ComponentBehavior: Bound
import QtQuick

Flickable {
    id: strip
    required property var people
    required property var services
    required property var lines
    property bool posting: false
    readonly property bool marked: services.length > 1
    readonly property var others: people.filter(person => !person.me)
    readonly property var yours: posting
                                 ? services.map(service => people.find(person => person.me && person.service === service)
                                                           ?? { me: true, service: service, name: "You", tooltip: "Post a Status", adding: true })
                                 : people.filter(person => person.me)
    readonly property int firstMuted: others.findIndex(person => person.muted)
    signal opened(var person)
    signal postAsked(string service)

    function lineOf(service: string): var {
        return lines.find(line => line !== null && line.view === service) ?? ({})
    }

    height: visible ? faces.implicitHeight : 0
    contentWidth: faces.implicitWidth
    flickableDirection: Flickable.HorizontalFlick
    boundsBehavior: Flickable.StopAtBounds
    clip: true

    WheelSideways { flickable: strip }

    Row {
        id: faces
        spacing: Tokens.statusFaceGap
        Repeater {
            model: strip.yours
            StatusFace {
                required property var modelData
                person: modelData
                adding: !!modelData.adding
                app: strip.marked ? strip.lineOf(modelData.service) : ({})
                onClicked: adding ? strip.postAsked(modelData.service) : strip.opened(modelData)
            }
        }
        Repeater {
            model: strip.others
            Row {
                id: entry
                required property var modelData
                required property int index
                spacing: Tokens.statusFaceGap
                Hairline {
                    visible: entry.index === strip.firstMuted
                    vertical: true
                    anchors.verticalCenter: parent.verticalCenter
                    height: Tokens.statusFace / 2
                }
                StatusFace {
                    person: entry.modelData
                    app: strip.marked ? strip.lineOf(entry.modelData.service) : ({})
                    onClicked: strip.opened(entry.modelData)
                }
            }
        }
    }
}
