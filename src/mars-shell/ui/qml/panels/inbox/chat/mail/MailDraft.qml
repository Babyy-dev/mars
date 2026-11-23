pragma ComponentBehavior: Bound
import QtQuick

Timer {
    id: draft

    property var job: blank("", "", false)

    interval: Tokens.inboxDraftSaveMs
    onTriggered: send(job)

    function blank(service: string, chat: string, ownThread: bool): var {
        return { service: service, chat: chat, ownThread: ownThread, pending: null, saving: false, after: [], kept: nothing() }
    }
    function nothing(): string {
        return written({ message: "", everyone: false, to: [], cc: [], bcc: [], subject: "", text: "", files: [] })
    }
    function written(values: var): string {
        return JSON.stringify([values.message, values.everyone, values.to, values.cc, values.bcc, values.subject, values.text, values.files])
    }
    function begin(service: string, chat: string, ownThread: bool): void {
        flush()
        job = blank(service, chat, ownThread)
    }
    function edited(values: var): void {
        if (job.service === "")
            return
        if (written(values) === job.kept) {
            cancel()
            return
        }
        job.pending = values
        restart()
    }
    function loaded(values: var): void {
        cancel()
        job.kept = written(values)
    }
    function flush(): void {
        if (!running)
            return
        stop()
        send(job)
    }
    function cancel(): void {
        stop()
        job.pending = null
    }
    function thread(): string { return job.chat }
    function afterSaves(then: var): void { whenSaved(job, then) }
    function discard(): void {
        const dropped = job
        cancel()
        job = blank("", "", false)
        whenSaved(dropped, () => {
            if (dropped.chat !== "")
                Core.call("inbox.drop_draft", { service: dropped.service, chat: dropped.chat }, Core.logged("inbox: drop_draft"))
        })
    }

    function whenSaved(saved: var, then: var): void {
        if (saved.saving)
            saved.after.push(then)
        else
            then()
    }
    function empty(values: var): bool {
        return [values.to, values.cc, values.bcc, values.files].every(list => list.length === 0)
            && values.subject.trim() === "" && values.text.trim() === ""
    }
    function send(saved: var): void {
        if (saved.saving || saved.pending === null)
            return
        const values = saved.pending
        saved.pending = null
        saved.kept = written(values)
        if (empty(values) && saved.chat === "")
            return
        saved.saving = true
        if (empty(values)) {
            Core.call("inbox.drop_draft", { service: saved.service, chat: saved.chat }, (ok, answer) => {
                Core.logged("inbox: drop_draft")(ok, answer)
                if (ok && saved.ownThread)
                    saved.chat = ""
                draft.settled(saved)
            })
            return
        }
        Core.call("inbox.save_draft", Object.assign({ service: saved.service, chat: saved.chat }, values), (ok, answer) => {
            Core.logged("inbox: save_draft")(ok, answer)
            if (ok && (answer.chat ?? "") !== "")
                saved.chat = answer.chat
            draft.settled(saved)
        })
    }
    function settled(saved: var): void {
        saved.saving = false
        if (saved.pending !== null && !(saved === job && running)) {
            send(saved)
            return
        }
        const after = saved.after
        saved.after = []
        after.forEach(then => then())
    }
}
