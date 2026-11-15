use tokio::sync::mpsc::UnboundedSender;

pub(crate) fn send_if_listening<T>(to: &UnboundedSender<T>, value: T) {
    to.send(value).ok();
}
