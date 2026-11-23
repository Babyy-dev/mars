pragma Singleton
pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    property var answer: null
    readonly property bool asking: answer !== null

    function ask(then: var): void {
        answer = then
        Shell.dispatch("open", "emoji", [])
    }
    function take(): var {
        const then = answer
        answer = null
        return then
    }
    function drop(): void { answer = null }
}
