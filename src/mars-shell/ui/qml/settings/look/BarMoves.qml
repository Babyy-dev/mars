pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    readonly property list<string> stripPlaces: ["left", "middle", "right"]

    function before(centre: real, line: real, wasBefore: bool): bool {
        return centre < line + (wasBefore ? Tokens.controlGap : -Tokens.controlGap)
    }

    function choiceOf(id: string, bar: var): var {
        if (id === "notifications")
            return { logo: bar.logo }
        if (id === "workspaces")
            return { workspaces: bar.workspaces }
        return { items: bar.items }
    }

    function others(ids: var, id: string): var {
        return ids.filter(other => other !== id)
    }

    function joinedRuns(id: string, index: int, items: var): var {
        const start = others(items.start, id), end = others(items.end, id)
        const edge = start.length
        if (index < edge || (index === edge && items.start.includes(id)))
            start.splice(index, 0, id)
        else
            end.splice(index - edge, 0, id)
        return { start: start, end: end }
    }

    function splitRuns(id: string, toStart: bool, index: int, items: var): var {
        const start = others(items.start, id), end = others(items.end, id)
        const run = toStart ? start : end
        run.splice(index, 0, id)
        return { start: start, end: end }
    }

    function itemRunsAt(id: string, x: real, width: real, bar: var, centres: var): var {
        const items = bar.items
        const shown = items.start.concat(items.end)
        const at = shown.indexOf(id)
        const passed = other => shown.indexOf(other) < at ? centres[other] <= x : centres[other] < x + width
        const count = ids => others(ids, id).filter(passed).length
        if (bar.workspaces !== "middle")
            return joinedRuns(id, count(shown), items)
        const toStart = before(x + width / 2, centres.workspaces, items.start.includes(id))
        return splitRuns(id, toStart, count(toStart ? items.start : items.end), items)
    }

    function itemRunsStepped(id: string, way: int, bar: var): var {
        const items = bar.items
        const visual = items.start.concat(items.end)
        if (bar.workspaces !== "middle")
            return joinedRuns(id, Math.max(0, Math.min(visual.length - 1, visual.indexOf(id) + way)), items)
        const inStart = items.start.includes(id)
        const run = inStart ? items.start : items.end
        const to = run.indexOf(id) + way
        if (to >= 0 && to < run.length)
            return splitRuns(id, inStart, to, items)
        if (inStart === (way > 0))
            return splitRuns(id, !inStart, inStart ? 0 : items.start.length, items)
        return items
    }

    function changeAt(id: string, x: real, width: real, bar: var, centres: var, barWidth: real): var {
        const centre = x + width / 2
        if (id === "notifications")
            return { logo: before(centre, barWidth / 2, bar.logo === "left") ? "left" : "right" }
        if (id === "workspaces")
            return { workspaces: before(centre, barWidth * Tokens.barStripEdgeShare, bar.workspaces === "left") ? "left"
                : before(centre, barWidth * (1 - Tokens.barStripEdgeShare), bar.workspaces !== "right") ? "middle" : "right" }
        return { items: itemRunsAt(id, x, width, bar, centres) }
    }

    function stepped(id: string, way: int, bar: var): var {
        if (id === "notifications")
            return { logo: way < 0 ? "left" : "right" }
        if (id === "workspaces")
            return { workspaces: stripPlaces[Math.max(0, Math.min(stripPlaces.length - 1, stripPlaces.indexOf(bar.workspaces) + way))] }
        return { items: itemRunsStepped(id, way, bar) }
    }

    function sameRuns(runs: var, shown: var): bool {
        return !!shown && JSON.stringify(runs.start) === JSON.stringify(shown.start) && JSON.stringify(runs.end) === JSON.stringify(shown.end)
    }

    function differs(change: var, bar: var): bool {
        if (change.items !== undefined && !sameRuns(change.items, bar.items))
            return true
        return (change.workspaces !== undefined && change.workspaces !== bar.workspaces)
            || (change.logo !== undefined && change.logo !== bar.logo)
    }

    function limits(id: string, bar: var, boxes: var, width: real): var {
        const starts = [Tokens.barSide], ends = [width - Tokens.barSide]
        const fences = id === "notifications" ? [] : id === "workspaces" ? ["notifications"] : ["notifications", "workspaces"]
        for (const fence of fences) {
            const box = boxes[fence]
            const side = fence === "notifications" ? bar.logo : bar.workspaces
            if (box && side === "left")
                starts.push(box.x + box.width + Tokens.controlGap)
            if (box && side === "right")
                ends.push(box.x - Tokens.controlGap)
        }
        return { least: Math.max(...starts), most: Math.min(...ends) - (boxes[id]?.width ?? 0) }
    }

    function held(x: real, limits: var, reach: real): real {
        if (x < limits.least)
            return limits.least + Tokens.resisted(x - limits.least, reach)
        if (x > limits.most)
            return limits.most + Tokens.resisted(x - limits.most, reach)
        return x
    }
}
