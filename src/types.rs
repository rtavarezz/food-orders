use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    pub name: String,
    pub temp: Temperature,
    pub price: f64,
    pub freshness: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Temperature {
    Hot,
    Cold,
    Room,
}

impl Temperature {
    pub fn ideal_storage(self) -> StorageLocation {
        match self {
            Temperature::Hot => StorageLocation::Heater,
            Temperature::Cold => StorageLocation::Cooler,
            Temperature::Room => StorageLocation::Shelf,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageLocation {
    Heater,
    Cooler,
    Shelf,
}

impl StorageLocation {
    pub fn as_str(self) -> &'static str {
        match self {
            StorageLocation::Heater => "heater",
            StorageLocation::Cooler => "cooler",
            StorageLocation::Shelf => "shelf",
        }
    }

    pub fn capacity(self) -> usize {
        match self {
            StorageLocation::Heater | StorageLocation::Cooler => 6,
            StorageLocation::Shelf => 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Place,
    Move,
    Pickup,
    Discard,
}

impl ActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActionKind::Place => "place",
            ActionKind::Move => "move",
            ActionKind::Pickup => "pickup",
            ActionKind::Discard => "discard",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub timestamp: u64,
    pub id: String,
    pub action: String,
    pub target: String,
}

impl Action {
    pub fn new(kind: ActionKind, id: &str, target: StorageLocation) -> Self {
        Self {
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_micros() as u64,
            id: id.to_string(),
            action: kind.as_str().to_string(),
            target: target.as_str().to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HarnessOptions {
    pub rate: u64,
    pub min: u64,
    pub max: u64,
}

#[derive(Debug, Serialize)]
pub struct SolutionSubmission {
    pub options: HarnessOptions,
    pub actions: Vec<Action>,
}
