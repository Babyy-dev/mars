pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: forever

    required property var confirm

    function named(count: int, name: string): string {
        return count === 1 && name !== "" ? `“${name}”` : count === 1 ? "this item" : Format.count(count, "item", "items")
    }
    function ask(what: string, why: string, action: string, then: var): void {
        confirm.askBeforeDestroying(`Delete ${what} forever?`, `${why}This can't be undone.`, action, then)
    }
    function askToSkipTrash(count: int, name: string, then: var): void {
        ask(named(count, name), count === 1 ? "It won't go to the Trash. " : "They won't go to the Trash. ", "Delete Forever", then)
    }
    function askWhereNoTrash(count: int, name: string, then: var): void {
        ask(named(count, name), count === 1 ? "It can't go to the Trash here. " : "They can't go to the Trash here. ", "Delete Forever", then)
    }
    function askToPurge(count: int, name: string, then: var): void {
        ask(named(count, name), "", "Delete Forever", then)
    }
    function askToEmptyTrash(count: int, then: var): void {
        ask(count === 1 ? "the item in the Trash" : `all ${Format.count(count, "item", "items")} in the Trash`, "", "Empty Trash", then)
    }
}
