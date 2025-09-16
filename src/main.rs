use anyhow::Result;
use clap::Parser;
use client::MAX_SEED;
use std::time::Duration;

mod client;
mod kitchen;

#[derive(Parser)]
struct Args {
    #[arg(
        long,
        default_value = "https://api.cloudkitchens.com",
        help = "Challenge server endpoint"
    )]
    pub endpoint: String,

    #[arg(long, help = "Authorization token (required)")]
    pub auth: String,

    #[arg(short, long, default_value_t = String::default(), help = "Problem name (optional)")]
    pub name: String,

    #[arg(
        short,
        long,
        default_value = "0",
        value_parser = clap::value_parser!(u64).range(0..MAX_SEED),
        help = "Problem seed (optional)"
    )]
    pub seed: u64,

    #[arg(
        short,
        long,
        default_value = "500",
        help = "Inverse order rate in milliseconds"
    )]
    rate: u64,

    #[arg(long, default_value = "4", help = "Minimum pickup time in seconds")]
    min: u64,

    #[arg(long, default_value = "8", help = "Maximum pickup time in seconds")]
    max: u64,
}

fn main() -> Result<()> {
    let args = Args::try_parse()?;

    let rate = Duration::from_millis(args.rate);
    let min = Duration::from_secs(args.min);
    let max = Duration::from_secs(args.max);

    let mut client = client::Client::new(&args.endpoint, &args.auth);
    let (orders, test_id) = client.challenge(&args.name, args.seed)?;

    // ------ Simulation harness logic goes here using rate, min and max ------
    
    println!("Received {} orders", orders.len());
    let actions = kitchen::run_simulation(orders, rate, min, max);

    // ------------------------------------------------------------------------

    let result = client.solve(&test_id, rate, min, max, &actions)?;

    println!("Test result: {result}");
    Ok(())
}
