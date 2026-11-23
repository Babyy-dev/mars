use std::time::Duration;

use mars_link_pointer::accessory_hid;
use mars_link_pointer::accessory_hid::AccessoryHid;
use mars_link_pointer::accessory_hid::VendorControl;
use tokio::time;

pub(crate) const RETRY_EVERY: Duration = Duration::from_secs(5);

pub(crate) async fn register_until(control: &impl VendorControl, device: &str, pause: Duration) {
    let mut last_refusal: Option<String> = None;
    loop {
        match accessory_hid::register(control, AccessoryHid::Mouse).await {
            Ok(()) => return,
            Err(error) => {
                let refusal = error.to_string();
                if last_refusal.as_deref() != Some(refusal.as_str()) {
                    log::info!(
                        "{device} took no pointer over the cable: {refusal}; asking again every {} s",
                        pause.as_secs()
                    );
                }
                last_refusal = Some(refusal);
            }
        }
        time::sleep(pause).await;
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::Mutex;
    use std::sync::PoisonError;

    use mars_link_pointer::accessory_hid::REGISTER_HID;

    use super::*;

    struct Stubborn {
        refusals_left: Mutex<usize>,
        registrations: Mutex<usize>,
    }

    impl VendorControl for Stubborn {
        async fn vendor_out(
            &self,
            request: u8,
            _value: u16,
            _index: u16,
            _data: &[u8],
        ) -> io::Result<()> {
            if request != REGISTER_HID {
                return Ok(());
            }
            *self
                .registrations
                .lock()
                .unwrap_or_else(PoisonError::into_inner) += 1;
            let mut left = self
                .refusals_left
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if *left == 0 {
                return Ok(());
            }
            *left -= 1;
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[tokio::test]
    async fn a_refused_registration_is_asked_again_until_it_takes() {
        let device = Stubborn {
            refusals_left: Mutex::new(3),
            registrations: Mutex::new(0),
        };
        time::timeout(
            Duration::from_secs(5),
            register_until(&device, "tab", Duration::from_millis(1)),
        )
        .await
        .expect("registered in the end");
        assert_eq!(
            *device
                .registrations
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            4
        );
    }
}
