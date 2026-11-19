pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: order
    property int from: -1
    property int to: -1
    property int landed: -1
    property int count: 0
    property real offset: 0
    property real step: 0
    property var spans: []
    property bool settling: false
    property var worn: ({})
    property var samples: []
    readonly property int movePx: 8
    readonly property int speedMs: 80
    readonly property real flingShare: 0.25
    signal moved(int from, int to)

    readonly property Timer settle: Timer {
        interval: 1500
        onTriggered: order.clear()
    }

    function span(index: int): real {
        return spans.length ? spans[index] : step
    }
    function reach(first: int, last: int): real {
        let sum = 0
        for (let i = first; i < last; i++)
            sum += span(i)
        return sum
    }
    function rest(index: int): real {
        if (from < 0)
            return 0
        if (index === from)
            return to > from ? reach(from + 1, to + 1) : -reach(to, from)
        if (from < to && index > from && index <= to)
            return -span(from)
        if (to < from && index >= to && index < from)
            return span(from)
        return 0
    }
    function held(index: int): bool {
        return index === from && !settling
    }
    function landing(index: int): bool {
        return index === (settling ? from : landed)
    }
    function place(): int {
        let at = from, edge = 0
        if (offset >= 0)
            for (; at < count - 1 && offset > edge + span(at + 1) / 2; at++)
                edge += span(at + 1)
        else
            for (; at > 0 && offset < edge - span(at - 1) / 2; at--)
                edge -= span(at - 1)
        return at
    }
    function speed(): real {
        const last = samples[samples.length - 1]
        if (samples.length < 2 || Clock.monotonic() - last[0] >= speedMs / 1000)
            return 0
        return (last[1] - samples[0][1]) / Math.max(last[0] - samples[0][0], 1e-3)
    }
    function letGo(): void {
        const lifted = worn[from]
        if (!lifted || settling)
            return
        const most = span(from) * flingShare * Math.sqrt(lifted.slide.k) * Math.E
        lifted.slide.value = offset
        lifted.slide.speed = Math.max(-most, Math.min(most, speed()))
    }

    function begin(index: int, among: int): void {
        clear()
        landed = -1
        count = among
        from = index
        to = index
    }
    function drag(travel: real): void {
        offset = Math.max(-reach(0, from), Math.min(reach(from + 1, count), travel))
        to = place()
        const now = Clock.monotonic()
        samples = samples.filter(s => now - s[0] < speedMs / 1000).concat([[now, offset]])
    }
    function release(): void {
        letGo()
        if (to === from) {
            const back = from
            clear()
            landed = back
            return
        }
        settling = true
        settle.restart()
        moved(from, to)
    }
    function clear(): void {
        letGo()
        settle.stop()
        settling = false
        from = -1
        to = -1
        offset = 0
        samples = []
    }

    function leftovers(): var {
        const a = from, b = to, left = []
        for (let i = 0; i < count; i++) {
            const was = i === b ? a : a < b && i >= a && i < b ? i + 1 : b < a && i > b && i <= a ? i - 1 : i
            left.push(worn[was] ? worn[was].slide.value - rest(was) : 0)
        }
        const arriving = to
        clear()
        landed = arriving
        return left
    }
    function carryOn(left: var): void {
        left.forEach((px, i) => {
            if (worn[i])
                worn[i].slide.value = px
        })
    }
    function commit(): void {
        if (settling)
            carryOn(leftovers())
        else
            clear()
    }
}
