pragma ComponentBehavior: Bound
pragma Singleton
import QtQuick

QtObject {
    id: format

    readonly property string datePattern: "ddd d MMM"
    readonly property string timePattern: "HH:mm"
    readonly property real dayMs: 86400000
    readonly property int dateFromDays: 7

    function two(n: int): string {
        return String(n).padStart(2, "0")
    }
    function clock(seconds: real): string {
        const whole = isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0
        const hours = Math.floor(whole / 3600)
        const minutes = Math.floor(whole % 3600 / 60)
        return hours > 0 ? `${hours}:${two(minutes)}:${two(whole % 60)}` : `${minutes}:${two(whole % 60)}`
    }
    function duration(seconds: real): string {
        const minutes = Math.round(seconds / 60)
        if (minutes >= 1440 && minutes % 1440 === 0) {
            const days = minutes / 1440
            return days === 1 ? "1 day" : `${days} days`
        }
        if (minutes < 60)
            return `${minutes} min`
        return minutes % 60 === 0 ? `${minutes / 60} h` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`
    }
    function byteUnit(count: real): var {
        return count >= 1e9 ? ["GB", 1e9] : count >= 1e6 ? ["MB", 1e6] : ["KB", 1e3]
    }
    function byteAmount(count: real, unit: var): string {
        const amount = count / unit[1]
        if (unit[0] === "KB")
            return `${Math.max(1, Math.round(amount))}`
        return amount >= 10 ? `${Math.round(amount)}` : amount.toFixed(1)
    }
    function bytes(count: real): string {
        const unit = byteUnit(count)
        return `${byteAmount(count, unit)} ${unit[0]}`
    }
    function bytesOf(done: real, total: real): string {
        const unit = byteUnit(total)
        return `${byteAmount(done, unit)} of ${byteAmount(total, unit)} ${unit[0]}`
    }
    function charge(charging: bool, seconds: var): string {
        if (!charging)
            return ""
        return seconds === null || seconds === undefined || seconds < 0 ? "Charging" : `Full in ${duration(seconds)}`
    }
    function laptopCharge(battery: var): string {
        const watts = battery.watts ?? 0
        const seconds = battery.seconds
        const known = seconds !== null && seconds !== undefined
        if (battery.draining)
            return known ? `Plugged in · draining to ${battery.limit}% · ${duration(seconds)}` : `Plugged in · draining to ${battery.limit}%`
        if (battery.charging)
            return watts > 0 ? `${charge(true, seconds)} · ${watts.toFixed(0)} W` : charge(true, seconds)
        if (battery.status === "Discharging" && known)
            return `${watts.toFixed(1)} W · ${duration(seconds)} left`
        if (battery.status === "Not charging")
            return battery.held ? `Plugged in · held at ${battery.limit}%` : "Plugged in · not charging"
        return battery.status === "Full" ? "Plugged in · full" : battery.status ?? ""
    }
    function laptopTooltip(battery: var): string {
        const detail = laptopCharge(battery)
        return battery.mode ? `${detail}\n${battery.mode} mode` : detail
    }
    function linkName(link: string): string {
        return ({ cable: "Cable", wifi: "Same Wi-Fi network", wifi_direct: "Direct link" })[link] ?? ""
    }
    function deviceCalled(name: string): string {
        const owned = name.match(/^\S+['’]s\s+(.+)$/)
        return owned ? owned[1] : name
    }
    function blocked(code: string, control: string, name: string): string {
        const doing = ({
            sound: "play this laptop's sound on it",
            webcam: "use its camera here",
            microphone: "use its microphone here",
            pointer: "move your pointer onto it",
            extend: "extend your display to it"
        })[control] ?? "use this"
        const device = deviceCalled(name)
        if (code === "app")
            return `Update Mars Link on the ${device} to ${doing}.`
        return `The ${device} can't do this right now.`
    }
    function degrees(celsius: real): string {
        return `${Math.round(celsius)} °C`
    }
    function storage(free: real, total: real): string {
        return `${bytes(free)} free of ${bytes(total)}`
    }
    function lastSeen(seconds: var): string {
        return seconds ? `Last seen ${since(seconds * 1000)}` : "Not nearby"
    }
    function dateAgo(seconds: real): string {
        const now = new Date()
        const then = new Date(now.getTime() - seconds * 1000)
        return Qt.formatDate(then, then.getFullYear() === now.getFullYear() ? "d MMM" : "MMM yyyy")
    }
    function ago(seconds: real): string {
        if (seconds < 60)
            return "just now"
        if (seconds >= dateFromDays * dayMs / 1000)
            return dateAgo(seconds)
        if (seconds >= dayMs / 1000) {
            const days = Math.floor(seconds * 1000 / dayMs)
            return days === 1 ? "1 day ago" : `${days} days ago`
        }
        return `${duration(seconds)} ago`
    }
    function since(ms: real): string {
        void Clock.minute
        return ago((Date.now() - ms) / 1000)
    }
    function joined(ms: real): string {
        return ms ? `Joined ${since(ms)}` : "Never joined"
    }
    function lastJoined(ms: real): string {
        if (!ms)
            return "Never"
        const text = since(ms)
        return text.charAt(0).toUpperCase() + text.slice(1)
    }
    function timeOfDay(when: date): string {
        return Qt.formatTime(when, timePattern)
    }
    function day(when: date): string {
        const today = new Date()
        const diff = Math.round((new Date(when).setHours(0, 0, 0, 0) - today.setHours(0, 0, 0, 0)) / dayMs)
        return diff === 0 ? "Today" : diff === 1 ? "Tomorrow" : diff === -1 ? "Yesterday" : Qt.formatDate(when, datePattern)
    }
    function dateTime(when: date): string {
        return `${Qt.formatDate(when, datePattern)}, ${timeOfDay(when)}`
    }
}
