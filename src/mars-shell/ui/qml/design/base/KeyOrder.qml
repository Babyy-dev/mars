import QtQuick

ListModel {
    id: order

    function follow(keys: list<string>): void {
        for (let i = order.count - 1; i >= 0; --i)
            if (!keys.includes(order.get(i).key))
                order.remove(i)
        keys.forEach((key, i) => {
            let at = -1
            for (let j = i; j < order.count && at < 0; ++j)
                if (order.get(j).key === key)
                    at = j
            if (at < 0)
                order.insert(i, { key: key })
            else if (at !== i)
                order.move(at, i, 1)
        })
    }
}
