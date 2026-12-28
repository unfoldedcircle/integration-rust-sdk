## ADDED Requirements

### Requirement: The WebSocket crates log at most at info by default
The log output SHALL let the records of `tungstenite` and `tokio_tungstenite` through only from
info, whatever the level of the driver and also when it is changed or overridden while the
driver runs, unless `RUST_LOG` or a filter set by the driver has a level for the crate; then
that level SHALL apply. Below a lower default level they SHALL log at the default level.

#### Scenario: A driver at trace
- **WHEN** a driver logs at trace without `RUST_LOG` and a Remote sends a `setup_driver` request with a value in `setup_data`
- **THEN** the log has no record of `tungstenite` or `tokio_tungstenite` below info, and the value is not in the log

#### Scenario: The records of the WebSocket crate are needed
- **WHEN** a driver starts with `RUST_LOG=info,tungstenite=trace`
- **THEN** the records of `tungstenite` are written from trace
