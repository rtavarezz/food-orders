use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};
use rand::Rng;
use crate::client::{Action, Order, PLACE, MOVE, PICKUP, DISCARD, HOT, COLD, ROOM, HEATER, COOLER, SHELF};

pub struct Kitchen {
    heater: Vec<String>,
    cooler: Vec<String>, 
    shelf: Vec<String>,
    orders: HashMap<String, StoredOrder>,
    actions: Vec<Action>,
}

struct StoredOrder {
    order: Order,
    placed_at: SystemTime,
    location: String,
}

impl Kitchen {
    pub fn new() -> Self {
        Self {
            heater: Vec::with_capacity(6),
            cooler: Vec::with_capacity(6),
            shelf: Vec::with_capacity(12),
            orders: HashMap::new(),
            actions: Vec::new(),
        }
    }

    pub fn place_order(&mut self, order: Order) {
        let placed_at = SystemTime::now();
        let order_id = order.id.clone();
        
        // Try ideal storage first
        let target = match order.temp.as_str() {
            HOT if self.heater.len() < 6 => {
                self.heater.push(order_id.clone());
                HEATER
            },
            COLD if self.cooler.len() < 6 => {
                self.cooler.push(order_id.clone());
                COOLER
            },
            _ if self.shelf.len() < 12 => {
                self.shelf.push(order_id.clone());
                SHELF
            },
            _ => {
                // Try moving from shelf to make room
                if self.try_move_from_shelf() && self.shelf.len() < 12 {
                    self.shelf.push(order_id.clone());
                    SHELF
                } else {
                    // Discard worst from shelf
                    self.discard_worst_from_shelf();
                    self.shelf.push(order_id.clone());
                    SHELF
                }
            }
        };

        let stored = StoredOrder {
            order,
            placed_at,
            location: target.to_string(),
        };
        
        self.orders.insert(order_id.clone(), stored);
        self.log_action(&order_id, PLACE, target, placed_at);
    }

    pub fn pickup_order(&mut self, order_id: &str) -> bool {
        let pickup_time = SystemTime::now();
        
        if let Some(stored) = self.orders.remove(order_id) {
            // Remove from storage location
            self.remove_from_location(&stored.location, order_id);
            
            // Check if expired
            if self.is_expired(&stored, pickup_time) {
                self.log_action(order_id, DISCARD, &stored.location, pickup_time);
                false
            } else {
                self.log_action(order_id, PICKUP, &stored.location, pickup_time);
                true
            }
        } else {
            false
        }
    }

    pub fn get_actions(&self) -> Vec<Action> {
        self.actions.clone()
    }

    fn try_move_from_shelf(&mut self) -> bool {
        for i in 0..self.shelf.len() {
            let order_id = &self.shelf[i];
            if let Some(stored) = self.orders.get(order_id) {
                let can_move = match stored.order.temp.as_str() {
                    HOT if self.heater.len() < 6 => Some(HEATER),
                    COLD if self.cooler.len() < 6 => Some(COOLER),
                    _ => None,
                };
                
                if let Some(target) = can_move {
                    let order_id = self.shelf.remove(i);
                    if let Some(mut stored) = self.orders.remove(&order_id) {
                        stored.location = target.to_string();
                        match target {
                            HEATER => self.heater.push(order_id.clone()),
                            COOLER => self.cooler.push(order_id.clone()),
                            _ => unreachable!(),
                        }
                        self.orders.insert(order_id.clone(), stored);
                        self.log_action(&order_id, MOVE, target, SystemTime::now());
                        return true;
                    }
                }
            }
        }
        false
    }

    fn discard_worst_from_shelf(&mut self) {
        if let Some(worst_idx) = self.find_worst_shelf_order() {
            let order_id = self.shelf.remove(worst_idx);
            if let Some(stored) = self.orders.remove(&order_id) {
                self.log_action(&order_id, DISCARD, &stored.location, SystemTime::now());
            }
        }
    }

    fn find_worst_shelf_order(&self) -> Option<usize> {
        if self.shelf.is_empty() { return None; }
        
        let mut worst_idx = 0;
        let mut worst_score = f64::MAX;
        
        for (i, order_id) in self.shelf.iter().enumerate() {
            if let Some(stored) = self.orders.get(order_id) {
                let score = self.calculate_score(stored);
                if score < worst_score {
                    worst_score = score;
                    worst_idx = i;
                }
            }
        }
        Some(worst_idx)
    }

    fn calculate_score(&self, stored: &StoredOrder) -> f64 {
        let elapsed = SystemTime::now().duration_since(stored.placed_at).unwrap_or_default().as_secs_f64();
        let decay_rate = if stored.location == SHELF && stored.order.temp != ROOM { 2.0 } else { 1.0 };
        let remaining = (stored.order.freshness as f64) - (elapsed * decay_rate);
        remaining.max(0.0) / (stored.order.price as f64 + 1.0)
    }

    fn is_expired(&self, stored: &StoredOrder, current_time: SystemTime) -> bool {
        let elapsed = current_time.duration_since(stored.placed_at).unwrap_or_default().as_secs_f64();
        let decay_rate = if stored.location == SHELF && stored.order.temp != ROOM { 2.0 } else { 1.0 };
        let remaining = (stored.order.freshness as f64) - (elapsed * decay_rate);
        remaining <= 0.0
    }

    fn remove_from_location(&mut self, location: &str, order_id: &str) {
        match location {
            HEATER => self.heater.retain(|id| id != order_id),
            COOLER => self.cooler.retain(|id| id != order_id),
            SHELF => self.shelf.retain(|id| id != order_id),
            _ => {}
        }
    }

    fn log_action(&mut self, order_id: &str, action: &str, target: &str, timestamp: SystemTime) {
        let action = Action::new(order_id, action, target, timestamp);
        println!("[{}] {}: {} -> {}", action.timestamp, action.action, action.id, action.target);
        self.actions.push(action);
    }
}

pub fn run_simulation(orders: Vec<Order>, rate: Duration, min: Duration, max: Duration) -> Vec<Action> {
    let kitchen = Arc::new(Mutex::new(Kitchen::new()));
    let mut handles = vec![];

    // Schedule both placement and pickup for each order
    for (i, order) in orders.into_iter().enumerate() {
        let order_id = order.id.clone();
        
        // Place order after i * rate delay
        let place_delay = rate * i as u32;
        let pickup_delay = place_delay + Duration::from_millis(
            rand::rng().random_range(min.as_millis()..=max.as_millis()) as u64
        );
        
        // Placement thread
        let kitchen_place = Arc::clone(&kitchen);
        let handle = thread::spawn(move || {
            thread::sleep(place_delay);
            kitchen_place.lock().unwrap().place_order(order);
        });
        handles.push(handle);
        
        // Pickup thread - scheduled relative to placement time
        let kitchen_pickup = Arc::clone(&kitchen);
        let handle = thread::spawn(move || {
            thread::sleep(pickup_delay);
            kitchen_pickup.lock().unwrap().pickup_order(&order_id);
        });
        handles.push(handle);
    }

    // Wait for all operations
    for handle in handles {
        let _ = handle.join();
    }

    kitchen.lock().unwrap().get_actions()
}