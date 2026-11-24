pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: undoing

    required property FileBrowser browser
    required property ConfirmDialog confirm
    required property string window

    readonly property ForeverOffer forever: ForeverOffer {
        browser: undoing.browser
        window: undoing.window
        onOffered: (token, question) => undoing.confirm.askBeforeDestroying(question, "This can't be undone.", "Delete",
                                                                            () => undoing.forever.deleteForever(token))
    }

    function undo(): void {
        if (browser.elsewhere)
            return
        browser.run("fileops.undo", { window: window }, started => undoing.follow(started.job))
    }
    function follow(job: string): void {
        forever.follow(job)
    }
}
