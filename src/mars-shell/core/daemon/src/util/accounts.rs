use std::fs;

pub(crate) struct Accounts {
    users: Vec<(u32, String)>,
    groups: Vec<(u32, String)>,
}

impl Accounts {
    #[must_use]
    pub(crate) fn read() -> Accounts {
        Accounts::parse(
            &fs::read_to_string("/etc/passwd").unwrap_or_default(),
            &fs::read_to_string("/etc/group").unwrap_or_default(),
        )
    }

    #[must_use]
    pub(crate) fn parse(passwd: &str, group: &str) -> Accounts {
        Accounts {
            users: names_and_ids(passwd),
            groups: names_and_ids(group),
        }
    }

    #[must_use]
    pub(crate) fn user_name(&self, uid: u32) -> Option<&str> {
        name_of(&self.users, uid)
    }

    #[must_use]
    pub(crate) fn group_name(&self, gid: u32) -> Option<&str> {
        name_of(&self.groups, gid)
    }
}

fn names_and_ids(table: &str) -> Vec<(u32, String)> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let id = fields.nth(1)?.parse().ok()?;
            Some((id, name.to_string()))
        })
        .collect()
}

fn name_of(table: &[(u32, String)], id: u32) -> Option<&str> {
    table
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, name)| name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_first_line_with_the_id() {
        let accounts = Accounts::parse(
            "root:x:0:0:root:/root:/bin/bash\nmars:x:1000:1000::/home/mars:/bin/zsh\nbroken\n",
            "root:x:0:\nusers:x:100:mars\n",
        );
        assert_eq!(accounts.user_name(1000), Some("mars"));
        assert_eq!(accounts.user_name(7), None);
        assert_eq!(accounts.group_name(100), Some("users"));
    }
}
