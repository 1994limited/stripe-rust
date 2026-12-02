# tests/Stripe/TelemetryIdTest.php -> tests/telemetry_id_test.rs

All 9 PHP tests are ported with the same assertions.

- All tests: `putenv()` is `std::env::set_var`/`remove_var`. Because the environment is process-wide and Rust runs tests of one binary on several threads, every test holds a lock for its duration; the `@after` hook (`TelemetryId::reset()` and clearing `XDG_CONFIG_HOME`/`HOME`/`APPDATA`) is the `Drop` of the test fixture, which then also restores the variables the process started with.
- `testGetConfigDirUsesXdgConfigHome`, `testGetConfigDirFallsBackToHome`, `testGetConfigDirReturnsNullWhenNoHome`: `markTestSkipped` on Windows is an early return (Rust's test harness has no runtime skip).
