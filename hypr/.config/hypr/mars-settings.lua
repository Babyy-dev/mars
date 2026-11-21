-- Reads one table of ~/.config/mars/settings.toml (per machine, written by mars-core for the
-- Settings app). Only flat `key = value` lines: booleans, numbers and "strings".
return function(table_name)
    local config = os.getenv("XDG_CONFIG_HOME") or (os.getenv("HOME") .. "/.config")
    local values = {}
    local file = io.open(config .. "/mars/settings.toml")
    if not file then
        return values
    end
    local current
    for line in file:lines() do
        current = line:match("^%s*%[([^%]]+)%]%s*$") or current
        local key, raw = line:match("^%s*([%w_]+)%s*=%s*(.-)%s*$")
        if key and current == table_name then
            if raw == "true" or raw == "false" then
                values[key] = raw == "true"
            else
                values[key] = tonumber(raw) or raw:match('^"(.*)"$')
            end
        end
    end
    file:close()
    return values
end
