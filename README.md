# README

Author: `rtavarezz (Ricardo Tavarez)

## How to run

The `Dockerfile` defines a self-contained Rust reference environment.
Build and run the program using [Docker](https://docs.docker.com/get-started/get-docker/):
```
$ docker build -t challenge .
$ docker run --rm -it challenge --auth=<token>
```
If rust `1.89` or later is locally installed, run the program directly for convenience:
```
$ cargo run -- --auth=<your token>
```

## Discard criteria

When the shelf is full, orders are discarded based on the lowest score where:
**Score = remaining_freshness / (price + 1)**

This prioritizes keeping orders that are both fresher and more valuable. Uses linear scan for simplicity given the small shelf size (max 12 items).
