pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: cal
    name: "calendar"
    end: false
    contentReady: events.ready

    readonly property int cardWidth: 320
    readonly property int agendaMax: 260
    readonly property int armedMs: 3000
    readonly property string googleSettings: "https://calendar.google.com/calendar/r/settings"
    readonly property var monthNames: ["January", "February", "March", "April", "May", "June", "July",
                                       "August", "September", "October", "November", "December"]
    readonly property var dayNames: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]

    readonly property var summary: info.data
    readonly property var eventRows: events.list
    readonly property string today: summary.today ?? ""
    property string selected: ""
    property int year: 0
    property int month: 0
    property var days: []
    property string armedTimer: ""
    property string armedCalendar: ""
    property bool adding: false
    property string addError: ""
    property bool awaitingLink: false

    function iso(d: date): string {
        const p = n => (n < 10 ? "0" : "") + n
        return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
    }
    function parse(s: string): date { return new Date(Number(s.slice(0, 4)), Number(s.slice(5, 7)) - 1, Number(s.slice(8, 10))) }
    function addDays(s: string, n: int): string { const d = parse(s); d.setDate(d.getDate() + n); return iso(d) }
    function gridDays(y: int, m: int): var {
        const first = new Date(y, m - 1, 1)
        const back = (first.getDay() + 6) % 7
        const out = []
        for (let i = 0; i < 42; ++i)
            out.push(iso(new Date(y, m - 1, 1 - back + i)))
        return out
    }
    function dayTitle(s: string): string {
        const delta = Math.round((parse(s) - parse(today)) / 86400000)
        if (delta === 0) return "Today"
        if (delta === 1) return "Tomorrow"
        if (delta === -1) return "Yesterday"
        const d = parse(s)
        return `${dayNames[d.getDay()]} ${d.getDate()} ${monthNames[d.getMonth()]}`
    }

    function showMonth(y: int, m: int, dir: int): void {
        year = y
        month = m
        days = gridDays(y, m)
        monthPage.months.show({ year: y, month: m, days: days }, dir)
        Qt.callLater(fillMarks)
    }
    function showToday(): void {
        showMonth(Number(today.slice(0, 4)), Number(today.slice(5, 7)), 0)
        selected = today
    }
    function select(s: string, dir: var): void {
        if (s === "")
            return
        selected = s
        const y = Number(s.slice(0, 4)), m = Number(s.slice(5, 7))
        if (y !== year || m !== month)
            showMonth(y, m, dir === undefined ? (y * 12 + m > year * 12 + month ? 1 : -1) : dir)
    }
    function stepMonth(n: int): void {
        const k = year * 12 + month - 1 + n
        const y = Math.floor(k / 12), m = k % 12 + 1
        const last = new Date(y, m, 0).getDate()
        const t = parse(today)
        const want = (y === t.getFullYear() && m === t.getMonth() + 1) ? today : iso(new Date(y, m - 1, 1))
        selected = Number(want.slice(8, 10)) <= last ? want : iso(new Date(y, m - 1, last))
        showMonth(y, m, n)
    }

    function fillMarks(): void {
        const marks = {}
        for (const r of eventRows) {
            if (r.kind !== "event")
                continue
            const colours = marks[r.day] ?? []
            colours.push(r.color)
            marks[r.day] = colours
        }
        if (monthPage.months.current)
            monthPage.months.current.marks = marks
    }

    function reply(what: string): var { return Core.logged(`calendar: ${what}`) }
    function join(item: var): void {
        Core.call("calendar.join", { id: item.id, link: item.link }, reply("join"))
        close()
    }
    function cancelTimer(id: string): void {
        if (armedTimer === id) {
            armedTimer = ""
            Core.call("launcher.cancel_timer", { id: id }, reply("cancel"))
        } else {
            armedTimer = id
            armTimer.restart()
        }
    }
    function removeCalendar(id: string): void {
        if (armedCalendar === id) {
            armedCalendar = ""
            Core.call("calendar.remove", { id: id }, reply("remove"))
        } else {
            armedCalendar = id
            armTimer.restart()
        }
    }
    function linkOf(text: string): string {
        const t = text.trim()
        return /^(https?|webcal):\/\/\S+$/.test(t) ? t : ""
    }
    function addCalendar(): void {
        const url = linkOf(listPage.adder.text)
        if (url === "" || adding)
            return
        adding = true
        addError = ""
        Core.call("calendar.add", { url: url }, (ok, r) => {
            cal.adding = false
            if (!ok) {
                cal.addError = r.msg ?? "Couldn't open that link"
                return
            }
            listPage.adder.text = ""
            pages.go("main")
        })
    }
    function clipboardLink(): string {
        const text = Shell.clipboardText()
        const url = linkOf(text)
        return url !== "" && (url.indexOf(".ics") >= 0 || url.indexOf("/ical/") >= 0 || text.trim().startsWith("webcal")) ? url : ""
    }
    function openCalendars(prefill: string): void {
        armedCalendar = ""
        addError = ""
        pages.go("calendars")
        listPage.adder.focusField()
        if (prefill !== "")
            listPage.adder.text = prefill
        else if (listPage.adder.text === "")
            listPage.adder.text = clipboardLink()
    }
    function getLink(): void {
        Core.call("spawn.cmd", { argv: ["xdg-open", googleSettings], app: true }, reply("google"))
        awaitingLink = true
        close()
    }

    onOpening: {
        armedTimer = ""
        armedCalendar = ""
        pages.jump("main")
        if (today !== "")
            showToday()
        if (awaitingLink) {
            awaitingLink = false
            const url = clipboardLink()
            if (url !== "")
                openCalendars(url)
        }
    }
    onKeyPressed: event => {
        if (pages.current !== "main") {
            if (event.key === Qt.Key_Escape) {
                pages.go("main")
                event.accepted = true
            }
            return
        }
        const step = { [Qt.Key_Left]: -1, [Qt.Key_Right]: 1, [Qt.Key_Up]: -7, [Qt.Key_Down]: 7 }[event.key]
        if (step !== undefined)
            select(addDays(selected, step))
        else if (event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown)
            stepMonth(event.key === Qt.Key_PageUp ? -1 : 1)
        else if (event.key === Qt.Key_Home)
            select(today)
        else
            return
        event.accepted = true
    }
    onTodayChanged: {
        if (!isOpen || today === "")
            return
        if (month === 0) {
            showToday()
            return
        }
        const was = selected
        showMonth(year, month, 0)
        if (was !== "" && Math.abs(parse(today) - parse(was)) <= 86400000)
            select(today, 0)
    }

    Timer {
        id: armTimer
        interval: cal.armedMs
        onTriggered: { cal.armedTimer = ""; cal.armedCalendar = "" }
    }

    Topic { id: info; name: "calendar" }
    Topic {
        id: events
        name: cal.inUse && cal.days.length ? `calendar.events/${cal.days[0]}/${cal.days[41]}` : ""
    }
    onEventRowsChanged: fillMarks()

    Glass {
        padded: true
        width: cal.cardWidth
        height: pages.implicitHeight + 2 * Tokens.pad + 2

        Pages {
            id: pages
            width: cal.cardWidth - 2 * Tokens.pad - 2
            backLabel: "Calendar"
            onBack: go("main")

            MonthPage { id: monthPage; calendar: cal }
            CalendarListPage { id: listPage; calendar: cal }
        }
    }
}
