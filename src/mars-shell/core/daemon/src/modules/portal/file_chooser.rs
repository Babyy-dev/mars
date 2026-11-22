use std::sync::Arc;

use serde_json::json;
use tokio::sync::Notify;
use zbus::object_server::ObjectServer;
use zbus::zvariant::OwnedObjectPath;

use super::pick_options::{Asked, ChooserOptions, Method, Pick, Results};
use super::request::Request;
use crate::hub::Hub;
use crate::mailbox::CANCELED;
use crate::util::file_chooser::{self, AskingApp, PICK};

const FILES: &str = "files";
const PICK_CANCEL: &str = "files.pick_cancel";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Response {
    Chosen,
    Canceled,
    Other,
}

impl From<Response> for u32 {
    fn from(response: Response) -> u32 {
        match response {
            Response::Chosen => 0,
            Response::Canceled => 1,
            Response::Other => 2,
        }
    }
}

struct Call {
    method: Method,
    handle: OwnedObjectPath,
    app_id: String,
    title: String,
    options: ChooserOptions,
}

pub(super) struct FileChooser {
    hub: Hub,
}

impl FileChooser {
    pub(super) fn new(hub: Hub) -> FileChooser {
        FileChooser { hub }
    }

    async fn answered(&self, server: &ObjectServer, call: Call) -> (u32, Results) {
        let closed = Arc::new(Notify::new());
        let handle = call.handle.clone();
        if let Err(error) = server.at(&handle, Request::new(Arc::clone(&closed))).await {
            log::warn!("portal: exporting the request {handle}: {error}");
            return (Response::Other.into(), Results::default());
        }
        let (response, results) = self.picked(call, &closed).await;
        if let Err(error) = server.remove::<Request, _>(&handle).await {
            log::warn!("portal: removing the request {handle}: {error}");
        }
        (response.into(), results)
    }

    async fn picked(&self, call: Call, closed: &Notify) -> (Response, Results) {
        let pick_id = call.handle.to_string();
        let pick = Pick::of(Asked {
            method: call.method,
            pick: pick_id.clone(),
            app: AskingApp::of_id(&call.app_id),
            title: call.title,
            options: call.options,
        });
        tokio::select! {
            answer = file_chooser::picked(&self.hub, &pick.args) => match answer {
                Ok(answer) => (Response::Chosen, pick.results(&answer)),
                Err(error) if error.code == CANCELED => (Response::Canceled, Results::default()),
                Err(error) => {
                    log::warn!("portal: {PICK}: {} ({})", error.msg, error.code);
                    (Response::Other, Results::default())
                }
            },
            () = closed.notified() => {
                self.hub.tell(FILES, PICK_CANCEL, json!({"pick": pick_id}));
                (Response::Other, Results::default())
            }
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    #[expect(
        unused_variables,
        reason = "the picker is centred on the focused output, so the parent window isn't needed"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "the portal's D-Bus method takes five arguments, plus the object server"
    )]
    async fn open_file(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: ChooserOptions,
    ) -> (u32, Results) {
        let call = Call {
            method: Method::OpenFile,
            handle,
            app_id,
            title,
            options,
        };
        self.answered(server, call).await
    }

    #[expect(
        unused_variables,
        reason = "the picker is centred on the focused output, so the parent window isn't needed"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "the portal's D-Bus method takes five arguments, plus the object server"
    )]
    async fn save_file(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: ChooserOptions,
    ) -> (u32, Results) {
        let call = Call {
            method: Method::SaveFile,
            handle,
            app_id,
            title,
            options,
        };
        self.answered(server, call).await
    }

    #[expect(
        unused_variables,
        reason = "the picker is centred on the focused output, so the parent window isn't needed"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "the portal's D-Bus method takes five arguments, plus the object server"
    )]
    async fn save_files(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: ChooserOptions,
    ) -> (u32, Results) {
        let call = Call {
            method: Method::SaveFiles,
            handle,
            app_id,
            title,
            options,
        };
        self.answered(server, call).await
    }
}
