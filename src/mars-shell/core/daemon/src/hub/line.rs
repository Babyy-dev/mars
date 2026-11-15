use std::sync::Arc;

use mars_core_proto::FromCore;

pub(super) type Line = Arc<[u8]>;

pub(crate) fn line(msg: &FromCore) -> Line {
    msg.to_line().into()
}
