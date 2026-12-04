pub use protonbuddy_lib::settings::AppSettings;
use protonbuddy_lib::settings::{SaveOutcome, SettingsError};

#[derive(Debug, Default, PartialEq)]
pub enum SaveState {
    #[default]
    Loading,
    Ready,
    Saving,
    Saved,
    PublishedButUnsynced,
    Failed(SettingsError),
}

/// At most one background write; completion never replaces newer user intent.
#[derive(Default)]
pub struct SettingsPersistence {
    pub state: SaveState,
    in_flight: Option<AppSettings>,
}
impl SettingsPersistence {
    pub fn begin(&mut self, desired: &AppSettings) -> Option<AppSettings> {
        match self.in_flight {
            Some(_) => None,
            None => {
                self.state = SaveState::Saving;
                self.in_flight = Some(desired.clone());
                Some(desired.clone())
            }
        }
    }
    /// True requests one coalesced write of the newest snapshot.
    pub fn complete(
        &mut self,
        desired: &AppSettings,
        result: Result<SaveOutcome, SettingsError>,
    ) -> bool {
        let completed = self.in_flight.take();
        if completed
            .as_ref()
            .is_some_and(|snapshot| snapshot != desired)
        {
            self.state = SaveState::Ready;
            return true;
        }
        self.state = match result {
            Ok(SaveOutcome::Saved) => SaveState::Saved,
            Ok(SaveOutcome::PublishedButUnsynced { .. }) => SaveState::PublishedButUnsynced,
            Err(error) => SaveState::Failed(error),
        };
        false
    }
    pub fn message(&self) -> String {
        match &self.state {
            SaveState::Loading => "Loading settings...".to_owned(),
            SaveState::Ready => "Changes save automatically.".to_owned(),
            SaveState::Saving => "Saving latest settings...".to_owned(),
            SaveState::Saved => "Settings saved.".to_owned(),
            SaveState::PublishedButUnsynced => {
                "Settings written, but durability is uncertain. Retry saving.".to_owned()
            }
            SaveState::Failed(error) => format!("Not saved. {error}"),
        }
    }
}
