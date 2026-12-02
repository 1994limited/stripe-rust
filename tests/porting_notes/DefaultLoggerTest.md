# tests/Stripe/Util/DefaultLoggerTest.php -> tests/util_default_logger_test.rs

- `testDefaultLogger`: PHP captures `error_log()` output by pointing the `error_log` ini setting at a temporary file. There is no process-wide log destination in Rust (the default logger writes to stderr), so the test points the logger itself at the temporary file through the ported `$messageType`/`$destination` properties (`DefaultLogger::with_destination(path)`, i.e. `error_log($message, 3, $path)`) and makes the same assertion on the file contents.
