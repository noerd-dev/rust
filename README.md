# noerd for Rust

noerd for [Laravel for Rust](https://crates.io/crates/laravel-rust): the screen runtime, tenants, and the YAML-driven lists and details behind the noerd Vue frontend (`@noerd/vue`).

## Installation

```toml
[dependencies]
noerd = "0.0.1"
```

The database driver is MySQL by default. For another driver, turn the default off:

```toml
noerd = { version = "0.0.1", default-features = false, features = ["postgres"] }
```

Available drivers: `mysql`, `postgres`, `sqlite`.

## License

MIT
