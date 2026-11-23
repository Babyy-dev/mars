use rustix::process;

pub(crate) struct Ownership {
    uid: u32,
    groups: Vec<u32>,
}

impl Ownership {
    #[must_use]
    pub(crate) fn of_this_user() -> Ownership {
        let mut groups = vec![process::getgid().as_raw()];
        for gid in process::getgroups().unwrap_or_default() {
            if !groups.contains(&gid.as_raw()) {
                groups.push(gid.as_raw());
            }
        }
        Ownership {
            uid: process::getuid().as_raw(),
            groups,
        }
    }

    #[must_use]
    pub(crate) fn owns(&self, uid: u32) -> bool {
        self.uid == uid
    }

    #[must_use]
    pub(crate) fn is_in_group(&self, gid: u32) -> bool {
        self.groups.contains(&gid)
    }

    pub(super) fn groups(&self) -> impl Iterator<Item = u32> + '_ {
        self.groups.iter().copied()
    }
}
