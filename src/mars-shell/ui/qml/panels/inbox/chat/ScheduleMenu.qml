pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: schedule

    property string action: "Schedule"
    property var then: null
    readonly property int week: 7
    readonly property int monday: 1

    function morning(daysAhead: int): date {
        const day = new Date()
        day.setDate(day.getDate() + daysAhead)
        day.setHours(Tokens.scheduleMorningHour, 0, 0, 0)
        return day
    }
    function daysToMonday(): int {
        const days = (week + monday - new Date().getDay()) % week
        return days === 0 ? week : days
    }
    function choice(words: string, day: date): var {
        return [[Tokens.glyphSchedule, words, Qt.formatTime(day, "HH:mm")], () => schedule.then(day.getTime() / 1000)]
    }
    function ask(under: Item, heading: string, verb: string, picked: var): void {
        then = picked
        action = verb
        menu.underChoices = custom
        menu.under(under, [choice("Tomorrow", morning(1)), choice("Monday", morning(daysToMonday()))], heading)
    }

    Menu { id: menu }
    Component {
        id: custom
        WhenPicker {
            inset: Tokens.menuPad
            action: schedule.action
            onPicked: at => {
                menu.leave()
                schedule.then(at)
            }
        }
    }
}
