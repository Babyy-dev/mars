use std::sync::Arc;
use std::time::Duration;

use tokio::task;
use tokio::time;

use mars_fetch::http::Http;

pub(super) const PORTAL_URL: &str = "http://nmcheck.gnome.org/check_network_status.txt";
pub(super) const RECHECK_AFTER: Duration = Duration::from_mins(5);
const ONLINE_ANSWER: &str = "NetworkManager is online";
const ANSWER_BYTES: usize = 200;
const GIVE_UP_AFTER: Duration = Duration::from_secs(5);

pub(super) fn captive(http: &dyn Http) -> Option<bool> {
    let body = http.get(PORTAL_URL).ok()?;
    let head = &body[..body.len().min(ANSWER_BYTES)];
    Some(String::from_utf8_lossy(head).trim() != ONLINE_ANSWER)
}

pub(super) async fn check(http: Arc<dyn Http>) -> Option<bool> {
    let asked = task::spawn_blocking(move || captive(http.as_ref()));
    time::timeout(GIVE_UP_AFTER, asked).await.ok()?.ok()?
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use mars_fetch::http::HttpErr;

    struct Answers(Mutex<Vec<Result<Vec<u8>, HttpErr>>>);

    impl Http for Answers {
        fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
            assert_eq!(url, PORTAL_URL);
            self.0.lock().unwrap().remove(0)
        }

        fn get_with_secret_header(&self, url: &str, _header: &str) -> Result<Vec<u8>, HttpErr> {
            Err(HttpErr::Broken(format!("{url}: sent no secret header")))
        }
    }

    fn captive_after(answer: Result<Vec<u8>, HttpErr>) -> Option<bool> {
        captive(&Answers(Mutex::new(vec![answer])))
    }

    #[test]
    fn a_sign_in_page_sets_it_and_the_expected_answer_clears_it() {
        let login = b"<html><title>Sign in to Hotel WiFi</title></html>".to_vec();
        assert_eq!(captive_after(Ok(login)), Some(true));
        assert_eq!(captive_after(Ok(Vec::new())), Some(true));
        let online = b"NetworkManager is online\n".to_vec();
        assert_eq!(captive_after(Ok(online)), Some(false));
    }

    #[test]
    fn a_failed_check_says_nothing() {
        assert_eq!(captive_after(Err(HttpErr::Status(511))), None);
        assert_eq!(
            captive_after(Err(HttpErr::Offline("no route".into()))),
            None
        );
    }

    #[tokio::test]
    async fn the_check_runs_off_the_loop() {
        let online = b"NetworkManager is online".to_vec();
        let http: Arc<dyn Http> = Arc::new(Answers(Mutex::new(vec![Ok(online)])));
        assert_eq!(check(http).await, Some(false));
    }
}
