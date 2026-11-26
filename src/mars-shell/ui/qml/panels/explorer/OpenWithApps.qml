pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: openWith

    property string askedType: ""
    property var answer: ({})
    property var installed: []
    property string installedStamp: ""
    property string fetchingStamp: ""

    function ask(mime: string): void {
        if (mime !== askedType) {
            askedType = mime
            answer = ({})
        }
        Core.call("handlers.list", { mime: mime }, (ok, reply) => {
            if (!ok || openWith.askedType !== mime)
                return
            openWith.answer = reply
            openWith.fetchInstalled(reply.apps_stamp)
        })
    }
    function fetchInstalled(stamp: string): void {
        if (stamp === installedStamp || stamp === fetchingStamp)
            return
        fetchingStamp = stamp
        Core.call("handlers.all", {}, (ok, reply) => {
            openWith.fetchingStamp = ""
            if (!ok)
                return
            openWith.installed = reply.apps
            openWith.installedStamp = reply.stamp
        })
    }
    function offered(): list<var> {
        return [answer.default].concat(answer.recommended ?? [], answer.related ?? [])
                               .filter((app, at, all) => app && all.findIndex(other => other?.id === app.id) === at)
    }
    function othersThan(offered: list<var>): list<var> {
        return installed.filter(entry => !offered.some(known => known.id === entry.id))
    }
    function isDefault(app: var): bool {
        return app.id === answer.default?.id
    }
    function defaultSet(app: string): void {
        answer = Object.assign({}, answer, { default: { id: app } })
    }
}
