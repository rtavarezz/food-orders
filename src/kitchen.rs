use std::cmp::Ordering;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::collections::HashMap;
use std::time::Instant;

use crate::types::{Action, ActionKind, Order, StorageLocation};

/// Internal representation of an order tracked inside the kitchen.
struct StoredOrder {
    order: Order,
    remaining: f64,
    last_update: Instant,
    location: StorageLocation,
}

impl StoredOrder {
    fn new(order: Order, now: Instant) -> Self {
        let remaining = 0f64.max(order.freshness as f64);
        Self {
            order,
            remaining,
            last_update: now,
            location: StorageLocation::Shelf, 
        }
    }

    fn ideal_location(&self) -> StorageLocation {
        self.order.temp.ideal_storage()
    }

    fn decay_rate(&self) -> f64 {
        if self.location == self.ideal_location() {
            1.0
        } else {
            2.0
        }
    }

    fn update_remaining(&mut self, now: Instant) {
        let elapsed = now
            .saturating_duration_since(self.last_update)
            .as_secs_f64();
        if elapsed > 0.0 {
            self.remaining -= elapsed * self.decay_rate();
            if self.remaining < 0.0 {
                self.remaining = 0.0;
            }
            self.last_update = now;
        }
    }

    fn set_location(&mut self, location: StorageLocation, now: Instant) {
        self.update_remaining(now);
        self.location = location;
        self.last_update = now;
    }

    fn shelf_score(&self) -> f64 {
        // Small price bump so that zero-priced items still compete on remaining freshness.
        let price_weight = self.order.price + 1.0;
        (self.remaining.max(0.0)) / price_weight
    }

    fn is_expired(&self) -> bool {
        self.remaining <= 0.0
    }
}

#[derive(Debug, Clone)]
struct ShelfEntry {
    score: f64,
    seq: u64,
    id: String,
}

impl PartialEq for ShelfEntry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.seq == other.seq
    }
}

impl Eq for ShelfEntry {}

impl PartialOrd for ShelfEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ShelfEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        match self
            .score
            .partial_cmp(&other.score)
            .unwrap_or(Ordering::Equal)
        {
            Ordering::Equal => match self.seq.cmp(&other.seq) {
                Ordering::Equal => self.id.cmp(&other.id),
                ord => ord,
            },
            ord => ord,
        }
    }
}

pub struct Kitchen {
    orders: HashMap<String, StoredOrder>,
    heater: Vec<String>,
    cooler: Vec<String>,
    shelf: Vec<String>,
    // Tracks shelf eviction priority; worst score bubbles to the top.
    shelf_priorities: BinaryHeap<Reverse<ShelfEntry>>,
    sequence: u64,
    actions: Vec<Action>,
}

impl Kitchen {
    pub fn new() -> Self {
        Self {
            orders: HashMap::new(),
            heater: Vec::with_capacity(StorageLocation::Heater.capacity()),
            cooler: Vec::with_capacity(StorageLocation::Cooler.capacity()),
            shelf: Vec::with_capacity(StorageLocation::Shelf.capacity()),
            shelf_priorities: BinaryHeap::new(),
            sequence: 0,
            actions: Vec::new(),
        }
    }

    pub fn place_order(&mut self, order: Order) {
        let now = Instant::now();
        let stored = StoredOrder::new(order, now);
        let ideal = stored.ideal_location();

        if self.has_capacity(ideal) {
            self.insert_new_order(stored, ideal, now);
            return;
        }

        // Ideal location is full. Try the shelf before discarding.
        if self.has_capacity(StorageLocation::Shelf) {
            self.insert_new_order(stored, StorageLocation::Shelf, now);
            return;
        }

        if self.try_move_from_shelf(now) && self.has_capacity(StorageLocation::Shelf) {
            self.insert_new_order(stored, StorageLocation::Shelf, now);
            return;
        }

        // No room anywhere, discard worst shelf order and place the newcomer on the shelf.
        self.discard_worst(now);
        self.insert_new_order(stored, StorageLocation::Shelf, now);
    }

    pub fn pickup_order(&mut self, order_id: &str) -> bool {
        let now = Instant::now();
        let mut stored = match self.orders.remove(order_id) {
            Some(order) => order,
            None => return false,
        };

        let location = stored.location;
        self.remove_from_location(location, order_id);
        stored.update_remaining(now);

        if stored.is_expired() {
            self.log_action(ActionKind::Discard, order_id, location);
            false
        } else {
            self.log_action(ActionKind::Pickup, order_id, location);
            true
        }
    }

    pub fn get_actions(&self) -> Vec<Action> {
        self.actions.clone()
    }

    fn has_capacity(&self, location: StorageLocation) -> bool {
        self.location_len(location) < location.capacity()
    }

    fn location_len(&self, location: StorageLocation) -> usize {
        match location {
            StorageLocation::Heater => self.heater.len(),
            StorageLocation::Cooler => self.cooler.len(),
            StorageLocation::Shelf => self.shelf.len(),
        }
    }

    fn insert_new_order(
        &mut self,
        mut stored: StoredOrder,
        location: StorageLocation,
        now: Instant,
    ) {
        stored.set_location(location, now);
        let score = if location == StorageLocation::Shelf {
            Some(stored.shelf_score())
        } else {
            None
        };
        let id = stored.order.id.clone();

        self.orders.insert(id.clone(), stored);
        self.location_mut(location).push(id.clone());
        if let Some(score) = score {
            self.push_shelf_entry(id.clone(), score);
        }
        self.log_action(ActionKind::Place, &id, location);
    }

    fn try_move_from_shelf(&mut self, now: Instant) -> bool {
        let candidate = self.shelf.iter().position(|id| match self.orders.get(id) {
            Some(order) => {
                let ideal = order.ideal_location();
                ideal != StorageLocation::Shelf && self.has_capacity(ideal)
            }
            None => false,
        });

        let idx = match candidate {
            Some(i) => i,
            None => return false,
        };

        let id = self.shelf.remove(idx);
        if let Some(mut stored) = self.orders.remove(&id) {
            let target = stored.ideal_location();
            stored.set_location(target, now);
            self.location_mut(target).push(id.clone());
            self.orders.insert(id.clone(), stored);
            self.log_action(ActionKind::Move, &id, target);
            true
        } else {
            false
        }
    }

    fn discard_worst(&mut self, now: Instant) {
        while let Some(Reverse(entry)) = self.shelf_priorities.pop() {
            match self.orders.remove(&entry.id) {
                Some(mut stored) if stored.location == StorageLocation::Shelf => {
                    stored.update_remaining(now);
                    self.remove_from_location(StorageLocation::Shelf, &entry.id);
                    self.log_action(ActionKind::Discard, &entry.id, StorageLocation::Shelf);
                    return;
                }
                Some(stored) => {
                    // Another worker moved the order, so skip this stale heap entry.
                    self.orders.insert(entry.id.clone(), stored);
                }
                None => continue,
            }
        }
    }

    fn push_shelf_entry(&mut self, id: String, score: f64) {
        self.sequence += 1;
        self.shelf_priorities.push(Reverse(ShelfEntry {
            score,
            seq: self.sequence,
            id,
        }));
    }

    fn location_mut(&mut self, location: StorageLocation) -> &mut Vec<String> {
        match location {
            StorageLocation::Heater => &mut self.heater,
            StorageLocation::Cooler => &mut self.cooler,
            StorageLocation::Shelf => &mut self.shelf,
        }
    }

    fn remove_from_location(&mut self, location: StorageLocation, order_id: &str) {
        let list = self.location_mut(location);
        if let Some(pos) = list.iter().position(|id| id == order_id) {
            list.remove(pos);
        }
    }

    fn log_action(&mut self, kind: ActionKind, id: &str, target: StorageLocation) {
        let action = Action::new(kind, id, target);
        println!(
            "[{}] {}: {} -> {}",
            action.timestamp, action.action, action.id, action.target
        );
        self.actions.push(action);
    }
}
