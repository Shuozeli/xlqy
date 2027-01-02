//! Only the static, verified catalogue is persisted. A stale hash makes the
//! server send a fresh catalogue on the same login.
use super::WebClient;
use xlqy_wire::{catalogue_asset, S2cKind};

#[derive(Debug, Default)]
pub(super) struct Remembered {
    record: Vec<u8>,
    changed: bool,
    switched: bool,
}

impl WebClient {
    pub fn restore_catalogue(&mut self, record: Vec<u8>) {
        if !self.socket_open && !self.catalogue.changed {
            self.catalogue.record = record;
        }
    }

    pub fn take_catalogue(&mut self) -> Option<Vec<u8>> {
        std::mem::take(&mut self.catalogue.changed).then(|| self.catalogue.record.clone())
    }

    pub(super) fn locale_changing(&mut self) {
        // A previous language's answer might still be in flight.
        self.catalogue.switched = true;
    }

    pub(super) fn remember_catalogue(&mut self, frame: &[u8]) {
        if !self.catalogue.switched {
            self.catalogue.record = catalogue_asset::encode_in_band_record(self.locale, 0, frame);
            self.catalogue.changed = true;
        }
    }

    pub(super) fn install_catalogue(&mut self) -> u64 {
        self.catalogue.switched = false;
        let Some((hash, frame)) =
            catalogue_asset::decode_in_band_record(&self.catalogue.record, self.locale, 0)
        else {
            return 0;
        };
        let kind = xlqy_wire::decode_s2c(frame);
        if !matches!(kind, S2cKind::Catalogue(..)) {
            return 0;
        }
        self.display_names =
            xlqy_wire::i18n_link::display_names_of_frame(frame).unwrap_or_default();
        self.store.receive(kind);
        hash
    }
}
