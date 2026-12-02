pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: pick

    property var inEffect
    property bool oneAtATime: false
    property var matches: (asked, effect) => asked === effect
    property var held: undefined
    property var before: undefined
    property int pickId: 0
    property bool confirmed: false
    readonly property bool holding: held !== undefined
    readonly property var shown: holding ? held : inEffect

    onInEffectChanged: if (holding && landed()) held = undefined

    function landed(): bool {
        return matches(held, inEffect) || (confirmed && !matches(before, inEffect))
    }
    function choose(value: var, act: var): bool {
        if ((oneAtATime && holding && !confirmed) || matches(value, shown))
            return false
        held = value
        before = inEffect
        confirmed = false
        const mine = ++pickId
        if (act)
            act(value, (ok, reply) => pick.answered(mine, ok))
        else
            answered(mine, true)
        return true
    }
    function answered(mine: int, ok: bool): void {
        if (mine !== pickId || !holding)
            return
        confirmed = ok
        if (!ok || landed())
            held = undefined
    }
    function holds(value: var): bool {
        return holding && matches(value, held)
    }
}
