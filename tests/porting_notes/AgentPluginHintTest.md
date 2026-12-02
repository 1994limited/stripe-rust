# tests/Stripe/AgentPluginHintTest.php -> tests/agent_plugin_hint_test.rs

All 9 PHP tests are ported. Every one of them runs a PHP snippet in a subprocess (`php -r ...`) with a controlled environment and inspects its stderr. The Rust tests do the same with a real subprocess: the test binary re-executes itself on the extra, non-ported `subprocess_entry` test, which runs the scenario named in `STRIPE_HINT_TEST_SCENARIO` (`load`, `clients:<n>`, `request`).

PHP suppresses the hint under a test runner by checking whether PHPUnit is loaded. The Rust port (`AgentPluginHint::under_test_harness`) recognises cargo's test binaries by their location (`target/<profile>/deps/<name>-<hash>`) and nextest by its `NEXTEST` variable. So that the subprocess counts as an ordinary program, the tests run a copy of the test binary placed outside `deps`; the process-isolation test runs the original.

- `testEmitsNothingWhenSdkIsMerelyLoaded`: `require init.php` is a process that links the crate and calls nothing in it (scenario `load`).
- `testEmitsNothingWhenComposerAutoloadRuns`: Composer's autoloader is a second way to load the PHP SDK; a Rust crate has only one (linking it), so this runs the same `load` scenario as the previous test.
- `testEmitsHintWhenClaudecodeSet`, `testHintIsOnItsOwnLine`, `testEmitsHintOnlyOncePerProcess`, `testDoesNotEmitHintWhenNoClaudeEnvVarsSet`, `testDoesNotEmitHintWhenClaudecodeIsEmpty`: `new \Stripe\StripeClient(...)` N times is scenario `clients:<n>`; same stderr assertions.
- `testEmitsHintForRequestsMadeWithoutAClient`: `\Stripe\Customer::all()` is `api_resource::all` with a hand-declared `Customer` class (scenario `request`), so the test binary does not depend on the generated resources.
- `testDoesNotEmitHintUnderProcessIsolation`: PHP has no assertion and relies on PHPUnit's `@runInSeparateProcess` failing the test if the isolated child writes to stderr. Here the isolated child is the unmodified test-harness binary with `CLAUDECODE=1` constructing a client, and the test asserts its stderr is empty.
- The PHP SAPI check (`'cli' === PHP_SAPI`) has no Rust counterpart and is not ported; no test covers it.
