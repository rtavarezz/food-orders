mod kitchen;
mod types;

use std::env;
use std::thread;
use std::time::Duration;

use kitchen::Kitchen;
use rand::Rng;
use reqwest::blocking::Client;
use serde_json;
use types::{HarnessOptions, Order, SolutionSubmission};

const DEFAULT_RATE_MS: u64 = 500;
const DEFAULT_PICKUP_MIN_MS: u64 = 4_000;
const DEFAULT_PICKUP_MAX_MS: u64 = 8_000;

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {}", err);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let config = HarnessConfig::from_args(&args)?;

    let client = Client::new();
    let orders_response = fetch_orders(&client, &config.auth_token)?;
    let test_id = orders_response.test_id;
    let orders = orders_response.orders;

    println!("Received {} orders", orders.len());

    let kitchen = std::sync::Arc::new(std::sync::Mutex::new(Kitchen::new()));
    let mut handles = Vec::new();

    for order in orders {
        let pickup_delay =
            rand::thread_rng().gen_range(config.pickup_min_ms..=config.pickup_max_ms);
        let order_id = order.id.clone();
        {
            let mut guard = kitchen
                .lock()
                .map_err(|_| "kitchen lock poisoned".to_string())?;
            guard.place_order(order);
        }

        let kitchen_clone = std::sync::Arc::clone(&kitchen);
        handles.push(thread::spawn(move || {
            thread::sleep(Duration::from_millis(pickup_delay));
            if let Ok(mut guard) = kitchen_clone.lock() {
                let _ = guard.pickup_order(&order_id);
            }
        }));

        thread::sleep(Duration::from_millis(config.rate_ms));
    }

    for handle in handles {
        if let Err(_) = handle.join() {
            return Err("pickup worker panicked".to_string());
        }
    }

    let actions = kitchen
        .lock()
        .map_err(|_| "kitchen lock poisoned".to_string())?
        .get_actions();

    let submission = SolutionSubmission {
        options: HarnessOptions {
            rate: config.rate_ms * 1_000,
            min: config.pickup_min_ms * 1_000,
            max: config.pickup_max_ms * 1_000,
        },
        actions,
    };

    let result = submit_actions(&client, &config.auth_token, &test_id, &submission)?;
    println!("Result: {}", result);
    Ok(())
}

struct HarnessConfig {
    auth_token: String,
    rate_ms: u64,
    pickup_min_ms: u64,
    pickup_max_ms: u64,
}

impl HarnessConfig {
    fn from_args(args: &[String]) -> Result<Self, String> {
        let mut token: Option<String> = None;
        let mut rate_ms = DEFAULT_RATE_MS;
        let mut pickup_min_ms = DEFAULT_PICKUP_MIN_MS;
        let mut pickup_max_ms = DEFAULT_PICKUP_MAX_MS;

        let mut iter = args.iter().skip(1);
        while let Some(arg) = iter.next() {
            if arg == "--rate" {
                let value = iter
                    .next()
                    .ok_or_else(|| "--rate requires a value".to_string())?;
                rate_ms = parse_u64(value, "--rate")?;
            } else if let Some(value) = arg.strip_prefix("--rate=") {
                rate_ms = parse_u64(value, "--rate")?;
            } else if arg == "--pickup-min" {
                let value = iter
                    .next()
                    .ok_or_else(|| "--pickup-min requires a value".to_string())?;
                pickup_min_ms = parse_u64(value, "--pickup-min")?;
            } else if let Some(value) = arg.strip_prefix("--pickup-min=") {
                pickup_min_ms = parse_u64(value, "--pickup-min")?;
            } else if arg == "--pickup-max" {
                let value = iter
                    .next()
                    .ok_or_else(|| "--pickup-max requires a value".to_string())?;
                pickup_max_ms = parse_u64(value, "--pickup-max")?;
            } else if let Some(value) = arg.strip_prefix("--pickup-max=") {
                pickup_max_ms = parse_u64(value, "--pickup-max")?;
            } else if arg == "--help" || arg == "-h" {
                return Err(usage());
            } else if token.is_none() {
                token = Some(arg.to_string());
            } else {
                return Err(format!("unexpected argument: {}", arg));
            }
        }

        let auth_token = token.ok_or_else(|| usage())?;
        if pickup_min_ms > pickup_max_ms {
            return Err("pickup-min must be <= pickup-max".to_string());
        }

        Ok(Self {
            auth_token,
            rate_ms,
            pickup_min_ms,
            pickup_max_ms,
        })
    }
}

fn parse_u64(value: &str, flag: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|_| format!("{} expects a positive integer", flag))
}

fn usage() -> String {
    "Usage: food-orders <auth_token> [--rate <ms>] [--pickup-min <ms>] [--pickup-max <ms>]"
        .to_string()
}

struct OrdersResponse {
    test_id: String,
    orders: Vec<Order>,
}

fn fetch_orders(client: &Client, auth_token: &str) -> Result<OrdersResponse, String> {
    let url = format!(
        "https://api.cloudkitchens.com/interview/challenge/new?auth={}",
        auth_token
    );

    let response = client
        .get(&url)
        .send()
        .map_err(|err| format!("failed to fetch orders: {}", err))?
        .error_for_status()
        .map_err(|err| format!("server returned error: {}", err))?;

    let test_id = response
        .headers()
        .get("x-test-id")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| "missing x-test-id header".to_string())?
        .to_string();

    let orders: Vec<Order> = response
        .json()
        .map_err(|err| format!("failed to decode orders: {}", err))?;

    Ok(OrdersResponse { test_id, orders })
}

fn submit_actions(
    client: &Client,
    auth_token: &str,
    test_id: &str,
    submission: &SolutionSubmission,
) -> Result<String, String> {
    let url = format!(
        "https://api.cloudkitchens.com/interview/challenge/solve?auth={}",
        auth_token
    );

    let payload = serde_json::to_value(submission)
        .map_err(|err| format!("failed to serialize submission: {}", err))?;
    println!(
        "\nSolve request payload:\n{}",
        serde_json::to_string_pretty(&payload).unwrap_or_default()
    );

    client
        .post(&url)
        .header("x-test-id", test_id)
        .json(submission)
        .send()
        .map_err(|err| format!("failed to submit actions: {}", err))?
        .error_for_status()
        .map_err(|err| format!("submission rejected: {}", err))?
        .text()
        .map(|text| {
            println!("Solve response body: {}", text);
            text
        })
        .map_err(|err| format!("failed to read response: {}", err))
}
