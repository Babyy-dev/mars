pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    readonly property real leastShown: 0.1
    readonly property int wholeAbove: 10
    readonly property var levelWords: ({ low: "Low", medium: "Medium", high: "High" })
    readonly property real terabyte: 1e12
    readonly property real idleBelow: 1000
    readonly property var kindGlyphs: ({ core: Tokens.glyphCpu, shell: Tokens.glyphWindows, app: Tokens.glyphApps, system: Tokens.glyphCog })
    readonly property var systemGlyphs: ({ sound: Tokens.glyphSound, desktop: Tokens.glyphDesktop, portals: Tokens.glyphShareScreen })
    readonly property var kindLines: ({
        core: "Launcher search, focus boost and the rest of the background work",
        shell: "Bar, panels, lock screen and this window"
    })
    readonly property var rowLines: ({
        services: "Services that run for the whole machine",
        other: "The kernel, and sign-ins outside this desktop"
    })
    readonly property var countedWords: ({ core: "Counted in Mars core" })

    function percent(value: real): string {
        if (!(value > 0))
            return "0%"
        if (value < leastShown)
            return `${leastShown}%`
        return value < wholeAbove ? `${value.toFixed(1)}%` : `${Math.round(value)}%`
    }
    function bytes(count: real): string {
        if (count >= terabyte)
            return `${(count / terabyte).toFixed(1)} TB`
        return count > 0 ? Format.bytes(count) : "0 MB"
    }
    function known(value: var): bool {
        return value !== null && value !== undefined
    }
    function rate(bytesPerSecond: real): string {
        return bytesPerSecond < idleBelow ? "0 KB/s" : `${Format.bytes(bytesPerSecond)}/s`
    }
    function diskRate(bytesPerSecond: var): string {
        if (!known(bytesPerSecond))
            return "—"
        return bytesPerSecond < idleBelow ? "Idle" : rate(bytesPerSecond)
    }
    function network(rates: var): string {
        return rates ? `↓ ${rate(rates.down_bytes_per_second ?? 0)}   ↑ ${rate(rates.up_bytes_per_second ?? 0)}` : ""
    }
    function heatName(celsius: var): string {
        return known(celsius) ? "Temperature" : "Clock speed"
    }
    function heat(celsius: var, ghz: var): string {
        const parts = []
        if (known(celsius))
            parts.push(Format.degrees(celsius))
        if (known(ghz))
            parts.push(`${ghz.toFixed(1)} GHz`)
        return parts.join(" · ")
    }
    function secondsAgo(seconds: int): string {
        return seconds === 0 ? "now" : `${seconds} s ago`
    }
    function watts(value: var): string {
        return known(value) ? `${value.toFixed(1)} W` : ""
    }
    function energy(row: var): string {
        return levelWords[row.energy_level] ?? "—"
    }
    function glyphOf(row: var): string {
        const name = row.glyph ?? ""
        if (name !== "")
            return Tokens["glyph" + name[0].toUpperCase() + name.slice(1)] ?? ""
        return systemGlyphs[row.id] ?? kindGlyphs[row.kind] ?? ""
    }
    function counted(count: int, one: string, many: string): string {
        return count === 1 ? `1 ${one}` : `${count} ${many}`
    }
    function subOf(row: var, needsOff: string): string {
        if (row.state === "off")
            return "Off"
        if (needsOff !== "")
            return `Needs ${needsOff}, which is off`
        if ((row.detail ?? "") !== "")
            return row.detail
        if ((row.counted_in ?? null) !== null)
            return countedWords[row.counted_in] ?? ""
        const children = row.children ?? []
        const accounts = children.filter(child => child.kind === "account")
        if (accounts.length > 0) {
            const on = accounts.filter(child => child.state !== "off").length
            return on === accounts.length ? counted(on, "account", "accounts") : `${on} of ${accounts.length} accounts on`
        }
        if (row.kind === "app")
            return counted(children.filter(child => child.kind === "window").length, "window", "windows")
        return rowLines[row.id] ?? kindLines[row.kind] ?? ""
    }
}
