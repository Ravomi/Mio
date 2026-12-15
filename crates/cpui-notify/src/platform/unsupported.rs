//! Platforms without a supported notification service: Android and the web.

use std::sync::Arc;

use crate::shared::Shared;
use crate::{Error, Notification};

pub(crate) struct Backend;

impl Backend {
    pub(crate) fn new(_app_name: &str, _shared: Arc<Shared>) -> Result<Backend, Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn send(&self, _key: String, _notification: Notification) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn remove(&self, _key: &str) {}

    pub(crate) fn clear(&self) {}

    pub(crate) fn request_permission(&self) {}
}
