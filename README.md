# Food Order Fulfillment System

## Build and Run

```bash
cargo build --release
cargo run --release YOUR_AUTH_TOKEN [--rate 500] [--pickup-min 4000] [--pickup-max 8000]
```

`--rate` controls the delay (in ms) between placements. `--pickup-min` and
`--pickup-max` specify the closed interval (also ms) from placement to pickup
selection. Defaults match the challenge description.

## Discard Policy

When the shelf is full, orders are discarded based on the lowest score where:

**Score = remaining_freshness / (price + 1)**

Remaining freshness is continuously updated as orders move between locations.
The shelf keeps a binary heap of these scores so the worst candidate can be
evicted in logarithmic time even under concurrent traffic.
