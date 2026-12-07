# Development

[Back to the README](../README.md)

## Build from a clone

At the repo root:

```sh
cargo build --release --locked
cargo install --path . --locked
```

## Runtime shaders

GPUI's shaders are compiled at runtime (`runtime_shaders` feature), so no Metal shader compiler is needed.

## Releasing

See [Releasing](releasing.md).
