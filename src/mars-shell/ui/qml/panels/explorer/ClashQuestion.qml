pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: question

    required property string window
    required property ExplorerApp app
    required property FileBrowser browser
    property bool comparing: false
    property string notice: ""

    readonly property list<var> mine: question.app.jobs.askingIn(question.window)
    readonly property var asking: mine.length > 0 ? mine[mine.length - 1] : null
    readonly property string job: asking ? asking.id : ""
    readonly property int count: asking ? asking.ask.count : 0
    readonly property bool onlyNames: compare.rows.length > 0 && compare.clashing.length === 0

    function heading(): string {
        if (!asking)
            return ""
        if (onlyNames)
            return asking.ask.msg
        const into = Format.nameIn(asking.into)
        return count === 1 ? `An item already exists in “${into}”` : `${count} items already exist in “${into}”`
    }
    function doing(): string {
        if (!asking)
            return ""
        const from = asking.from ? ` from “${Format.nameIn(asking.from)}”` : ""
        return `${Format.jobVerb(asking.kind)} ${Format.count(asking.source_count, "item", "items")}${from}`
    }
    function answer(args: var): void {
        notice = ""
        Core.call("fileops.answer", Object.assign({ job: job }, args), (ok, reply) => {
            if (!ok)
                question.notice = Format.failure(reply)
        })
    }
    function cancelJob(): void {
        if (job !== "")
            Core.send("fileops.cancel", { job: job })
    }

    title: heading()
    cardWidth: comparing ? Tokens.explorerCompareWidth : Tokens.windowDialogWidth
    firstFocus: comparing ? continueButton : keepBothButton
    onJobChanged: {
        comparing = false
        notice = ""
        if (job !== "")
            open()
        else
            close()
    }
    onDismissed: {
        if (!comparing) {
            cancelJob()
            return
        }
        comparing = false
        open()
    }
    onComparingChanged: {
        if (comparing)
            continueButton.forceActiveFocus()
    }

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: question.doing()
    }
    ClashCompare {
        id: compare
        width: parent.width
        visible: question.comparing
        job: question.job
        browser: question.browser
        mostHeight: question.height * Tokens.explorerCompareMostOfWindow
    }
    Txt {
        width: parent.width
        visible: question.notice !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: question.notice
    }

    leading: [
        Button {
            visible: !question.comparing
            text: "Compare…"
            onClicked: question.comparing = true
        }
    ]
    buttons: [
        Button {
            visible: !question.comparing
            filled: true
            text: "Skip"
            onClicked: question.answer({ all: "skip" })
        },
        Button {
            id: keepBothButton
            visible: !question.comparing
            filled: true
            text: question.onlyNames ? "Change names" : "Keep both"
            onClicked: question.answer({ all: "keep_both" })
        },
        Button {
            visible: !question.comparing && !question.onlyNames
            kind: "primary"
            text: "Replace"
            onClicked: question.answer({ all: "replace" })
        },
        Button {
            visible: question.comparing
            filled: true
            text: "Cancel"
            onClicked: question.comparing = false
        },
        Button {
            id: continueButton
            visible: question.comparing
            kind: "primary"
            enabled: compare.rows.length > 0
            text: "Continue"
            onClicked: question.answer({ each: compare.answers() })
        }
    ]
}
