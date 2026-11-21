use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;

use mars_link_proto::PublicKey;
use tokio::sync::Notify;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;

use crate::hub::Notice;
use crate::lock::lock;

const MESSAGES_WAITING: usize = 256;

struct Waiting {
    notice: Notice,
    _room: Option<OwnedSemaphorePermit>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Waiting>,
    closed: bool,
    unheard: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    arrived: Notify,
}

pub(crate) struct NoticeSender {
    shared: Arc<Shared>,
    room: Arc<Semaphore>,
}

pub struct Notices {
    shared: Arc<Shared>,
}

pub(crate) fn notice_queue() -> (NoticeSender, Notices) {
    let shared = Arc::new(Shared::default());
    let sender = NoticeSender {
        shared: Arc::clone(&shared),
        room: Arc::new(Semaphore::new(MESSAGES_WAITING)),
    };
    (sender, Notices { shared })
}

impl NoticeSender {
    pub(crate) fn room(&self) -> Arc<Semaphore> {
        Arc::clone(&self.room)
    }

    pub(crate) fn send(&self, notice: Notice) {
        let mut queue = lock(&self.shared.queue);
        if queue.unheard {
            return;
        }
        let last = queue.waiting.back_mut().map(|waiting| &mut waiting.notice);
        match (last, notice) {
            (Some(Notice::DevicesChanged), Notice::DevicesChanged) => return,
            (
                Some(Notice::PairingCodeChanged { code }),
                Notice::PairingCodeChanged { code: newer },
            ) => {
                *code = newer;
                return;
            }
            (_, notice) => queue.waiting.push_back(Waiting {
                notice,
                _room: None,
            }),
        }
        drop(queue);
        self.shared.arrived.notify_one();
    }

    pub(crate) fn send_message(
        &self,
        peer: PublicKey,
        message: Vec<u8>,
        room: OwnedSemaphorePermit,
    ) {
        let mut queue = lock(&self.shared.queue);
        if queue.unheard {
            return;
        }
        queue.waiting.push_back(Waiting {
            notice: Notice::Message { peer, message },
            _room: Some(room),
        });
        drop(queue);
        self.shared.arrived.notify_one();
    }
}

impl Drop for NoticeSender {
    fn drop(&mut self) {
        lock(&self.shared.queue).closed = true;
        self.shared.arrived.notify_one();
    }
}

impl Drop for Notices {
    fn drop(&mut self) {
        let mut queue = lock(&self.shared.queue);
        queue.unheard = true;
        queue.waiting.clear();
    }
}

impl Notices {
    pub async fn recv(&mut self) -> Option<Notice> {
        loop {
            {
                let mut queue = lock(&self.shared.queue);
                if let Some(waiting) = queue.waiting.pop_front() {
                    return Some(waiting.notice);
                }
                if queue.closed {
                    return None;
                }
            }
            self.shared.arrived.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mars_link_proto::Identity;

    use super::*;

    const AT_ONCE: Duration = Duration::from_millis(50);

    fn message(sender: &NoticeSender, peer: PublicKey, byte: u8) {
        let room = sender
            .room()
            .try_acquire_owned()
            .expect("room for a message");
        sender.send_message(peer, vec![byte], room);
    }

    async fn next(notices: &mut Notices) -> Notice {
        tokio::time::timeout(AT_ONCE, notices.recv())
            .await
            .expect("a notice waits")
            .expect("the queue is open")
    }

    #[tokio::test]
    async fn repeats_in_a_row_fold_but_nothing_else_does() {
        let (sender, mut notices) = notice_queue();
        let peer = Identity::generate().public();
        sender.send(Notice::DevicesChanged);
        sender.send(Notice::DevicesChanged);
        message(&sender, peer, 1);
        message(&sender, peer, 1);
        sender.send(Notice::DevicesChanged);
        sender.send(Notice::PairingCodeChanged {
            code: "first".to_owned(),
        });
        sender.send(Notice::PairingCodeChanged {
            code: "latest".to_owned(),
        });
        sender.send(Notice::PairingEnded);
        sender.send(Notice::PairingEnded);
        drop(sender);

        assert!(matches!(next(&mut notices).await, Notice::DevicesChanged));
        assert!(matches!(next(&mut notices).await, Notice::Message { .. }));
        assert!(matches!(next(&mut notices).await, Notice::Message { .. }));
        assert!(matches!(next(&mut notices).await, Notice::DevicesChanged));
        let code = next(&mut notices).await;
        assert!(matches!(code, Notice::PairingCodeChanged { code } if code == "latest"));
        assert!(matches!(next(&mut notices).await, Notice::PairingEnded));
        assert!(matches!(next(&mut notices).await, Notice::PairingEnded));
        assert!(notices.recv().await.is_none());
    }

    #[tokio::test]
    async fn messages_wait_for_room_until_the_caller_takes_some() {
        let (sender, mut notices) = notice_queue();
        let peer = Identity::generate().public();
        for _ in 0..MESSAGES_WAITING {
            message(&sender, peer, 0);
        }
        let room = sender.room();
        assert!(room.try_acquire().is_err());
        let waiting = tokio::spawn(async move { room.acquire_owned().await });
        tokio::time::sleep(AT_ONCE).await;
        assert!(!waiting.is_finished());

        next(&mut notices).await;
        let taken = tokio::time::timeout(AT_ONCE, waiting).await;
        assert!(taken.expect("room was made").expect("joined").is_ok());
    }

    #[tokio::test]
    async fn nothing_waits_once_the_caller_is_gone() {
        let (sender, notices) = notice_queue();
        let peer = Identity::generate().public();
        for _ in 0..MESSAGES_WAITING {
            message(&sender, peer, 0);
        }
        drop(notices);
        for _ in 0..MESSAGES_WAITING * 2 {
            message(&sender, peer, 0);
        }
        sender.send(Notice::DevicesChanged);
    }

    #[tokio::test]
    async fn a_waiting_caller_hears_a_later_notice() {
        let (sender, mut notices) = notice_queue();
        let listening = tokio::spawn(async move { notices.recv().await });
        tokio::time::sleep(AT_ONCE).await;
        sender.send(Notice::PairingEnded);
        let heard = tokio::time::timeout(AT_ONCE, listening).await;
        assert!(matches!(
            heard.expect("in time").expect("joined"),
            Some(Notice::PairingEnded)
        ));
    }
}
