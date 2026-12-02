<?php

// Transpiles stripe-php's tests/Stripe/GeneratedExamplesTest.php into
// tests/generated_examples_test.rs.
//
// Usage: php tools/transpile_generated_examples.php /path/to/stripe-php > tests/generated_examples_test.rs
//
// With `--typed-params` it writes tests/generated_params_test.rs instead:
//
//   php tools/transpile_generated_examples.php /path/to/stripe-php --typed-params > tests/generated_params_test.rs
//
// the same tests, restricted to the examples that pass parameters, with the
// parameters built through the typed structs of `stripe::params` (derived
// from the example's array literal and the shape table of
// tools/params_shapes.php, which is what tools/generate.php generates the
// structs from). Each test asserts that the typed parameters convert to the
// same `Value` as the `json!` literal and then sends the typed version.
//
// The PHP test file is itself generated and uses a tiny subset of PHP, so this
// is a small recursive-descent parser over PHP's own tokenizer rather than a
// general PHP-to-Rust translator. It fails loudly on anything it does not
// understand.

if ($argc < 2) {
    fwrite(STDERR, "usage: php transpile_generated_examples.php /path/to/stripe-php\n");

    exit(1);
}
$root = rtrim($argv[1], '/');
require $root . '/init.php';

$TYPED = in_array('--typed-params', $argv, true);
$typed = null;
if ($TYPED) {
    require __DIR__ . '/docblock_types.php';
    require __DIR__ . '/params_shapes.php';
    require __DIR__ . '/typed_params_examples.php';
    $typed = new TypedParamsExamples(new ParamsPlanner());
}

$source = file_get_contents($root . '/tests/Stripe/GeneratedExamplesTest.php');
$tokens = array_values(array_filter(token_get_all($source), static function ($t) {
    return !is_array($t) || !in_array($t[0], [T_WHITESPACE, T_COMMENT, T_DOC_COMMENT], true);
}));

function snake($name)
{
    $s = preg_replace('/(?<=[a-z0-9])([A-Z])/', '_$1', $name);
    $s = preg_replace('/([A-Z]+)([A-Z][a-z])/', '$1_$2', $s);
    $s = strtolower($s);
    static $keywords = ['as', 'break', 'const', 'continue', 'crate', 'else', 'enum', 'extern', 'false', 'fn', 'for', 'if', 'impl', 'in', 'let', 'loop', 'match', 'mod', 'move', 'mut', 'pub', 'ref', 'return', 'self', 'static', 'struct', 'super', 'trait', 'true', 'type', 'unsafe', 'use', 'where', 'while', 'async', 'await', 'dyn', 'abstract', 'become', 'box', 'do', 'final', 'macro', 'override', 'priv', 'typeof', 'unsized', 'virtual', 'yield', 'try', 'gen'];

    return in_array($s, $keywords, true) ? $s . '_' : $s;
}

function rustStr($s)
{
    return json_encode($s, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
}

final class Parser
{
    public $t;
    public $i = 0;

    public function __construct($tokens)
    {
        $this->t = $tokens;
    }

    public function peek($o = 0)
    {
        return $this->t[$this->i + $o] ?? null;
    }

    public function is($what, $o = 0)
    {
        $tok = $this->peek($o);
        if (null === $tok) {
            return false;
        }
        if (is_string($what)) {
            return is_string($tok) ? $tok === $what : $tok[1] === $what;
        }

        return is_array($tok) && $tok[0] === $what;
    }

    public function next()
    {
        return $this->t[$this->i++];
    }

    public function expect($what)
    {
        if (!$this->is($what)) {
            $tok = $this->peek();
            $line = is_array($tok) ? $tok[2] : '?';
            $text = is_array($tok) ? $tok[1] : $tok;

            throw new RuntimeException('expected ' . (is_int($what) ? token_name($what) : $what) . " but got `{$text}` near line {$line}");
        }

        return $this->next();
    }

    public function text($tok)
    {
        return is_array($tok) ? $tok[1] : $tok;
    }

    // Parses an expression into a small AST:
    //   ['lit', php value] | ['array', [[key|null, node]...]] | ['const', name]
    //   | ['closure'] | ['class', name] | ['chain', base, [steps...]]
    public function expr()
    {
        $tok = $this->peek();
        if ($this->is('[')) {
            return $this->arr();
        }
        if ($this->is(T_CONSTANT_ENCAPSED_STRING)) {
            $this->next();

            return ['lit', eval('return ' . $tok[1] . ';')];
        }
        if ($this->is(T_LNUMBER) || $this->is(T_DNUMBER)) {
            $this->next();

            return ['num', $tok[1]];
        }
        if ($this->is('-')) {
            $this->next();
            $n = $this->next();

            return ['num', '-' . $n[1]];
        }
        if ($this->is(T_STATIC) && $this->is(T_FUNCTION, 1)) {
            // static function () {}
            $this->next();
            $this->next();
            $this->expect('(');
            $this->expect(')');
            $this->expect('{');
            $this->expect('}');

            return ['closure'];
        }
        if ($this->is(T_VARIABLE)) {
            return $this->chain();
        }
        if ($this->is(T_STRING) || $this->is(T_NAME_QUALIFIED) || $this->is(T_NAME_FULLY_QUALIFIED)) {
            $name = $this->next()[1];
            $lower = strtolower($name);
            if ('true' === $lower) {
                return ['lit', true];
            }
            if ('false' === $lower) {
                return ['lit', false];
            }
            if ('null' === $lower) {
                return ['lit', null];
            }
            if ($this->is(T_DOUBLE_COLON)) {
                $this->next();
                $member = $this->next();
                if (T_CLASS === $member[0]) {
                    return ['class', $name];
                }

                return ['const', $name . '::' . $member[1]];
            }

            return ['const', $name];
        }

        throw new RuntimeException('unexpected token `' . $this->text($tok) . '` near line ' . (is_array($tok) ? $tok[2] : '?'));
    }

    public function arr()
    {
        $this->expect('[');
        $items = [];
        while (!$this->is(']')) {
            $first = $this->expr();
            if ($this->is(T_DOUBLE_ARROW)) {
                $this->next();
                $items[] = [$first, $this->expr()];
            } else {
                $items[] = [null, $first];
            }
            if ($this->is(',')) {
                $this->next();
            }
        }
        $this->expect(']');

        return ['array', $items];
    }

    public function args()
    {
        $this->expect('(');
        $args = [];
        while (!$this->is(')')) {
            $args[] = $this->expr();
            if ($this->is(',')) {
                $this->next();
            }
        }
        $this->expect(')');

        return $args;
    }

    public function chain()
    {
        $base = $this->expect(T_VARIABLE)[1];
        $steps = [];
        while (true) {
            if ($this->is(T_OBJECT_OPERATOR)) {
                $this->next();
                $name = $this->next()[1];
                if ($this->is('(')) {
                    $steps[] = ['call', $name, $this->args()];
                } else {
                    $steps[] = ['prop', $name];
                }
            } elseif ($this->is('[')) {
                $this->next();
                $idx = $this->expr();
                $this->expect(']');
                $steps[] = ['index', $idx];
            } else {
                break;
            }
        }

        return ['chain', $base, $steps];
    }
}

// -- emitters ---------------------------------------------------------------

function jsonOf($node)
{
    switch ($node[0]) {
        case 'lit':
            if (null === $node[1]) {
                return 'null';
            }
            if (is_bool($node[1])) {
                return $node[1] ? 'true' : 'false';
            }

            return rustStr($node[1]);

        case 'num':
            return $node[1];

        case 'const':
            return rustOf($node);

        case 'array':
            $items = $node[1];
            // Mirror PHP array key semantics: numeric string keys are ints,
            // and an array whose keys are 0..n-1 is a list.
            $isList = true;
            $n = 0;
            foreach ($items as [$k, $v]) {
                if (null === $k) {
                    ++$n;

                    continue;
                }
                $key = 'lit' === $k[0] ? $k[1] : ('num' === $k[0] ? $k[1] + 0 : null);
                if ((is_int($key) || (is_string($key) && (string) (int) $key === $key)) && (int) $key === $n) {
                    ++$n;

                    continue;
                }
                $isList = false;

                break;
            }
            if ($isList) {
                return '[' . implode(', ', array_map(static function ($it) {
                    return jsonOf($it[1]);
                }, $items)) . ']';
            }
            $parts = [];
            $auto = 0;
            foreach ($items as [$k, $v]) {
                if (null === $k) {
                    $parts[] = rustStr((string) $auto++) . ': ' . jsonOf($v);
                } else {
                    $key = 'lit' === $k[0] ? $k[1] : $k[1];
                    $parts[] = rustStr((string) $key) . ': ' . jsonOf($v);
                }
            }

            return '{' . implode(', ', $parts) . '}';
    }

    throw new RuntimeException('cannot emit JSON for node ' . $node[0]);
}

function rustOf($node)
{
    switch ($node[0]) {
        case 'const':
            if ('MOCK_URL' === $node[1]) {
                return 'mock_url()';
            }
            if (preg_match('/^BaseStripeClient::(DEFAULT_[A-Z_]+_BASE)$/', $node[1], $m)) {
                return 'stripe::base_stripe_client::' . $m[1];
            }

            throw new RuntimeException('unknown constant ' . $node[1]);

        case 'lit':
            if (is_string($node[1])) {
                return rustStr($node[1]);
            }
            if (is_bool($node[1])) {
                return $node[1] ? 'true' : 'false';
            }

            return '()';

        case 'num':
            return $node[1];

        case 'array':
            return 'json!(' . jsonOf($node) . ')';

        case 'closure':
            return '&mut |_chunk: &[u8]| {}';
    }

    throw new RuntimeException('cannot emit Rust for node ' . $node[0]);
}

function rustClass($phpName)
{
    $parts = explode('\\', ltrim($phpName, '\\'));
    if ('Stripe' === $parts[0]) {
        array_shift($parts);
    }
    $class = array_pop($parts);

    return 'stripe::' . implode('', array_map(static function ($p) {
        return snake($p) . '::';
    }, $parts)) . $class;
}

function optValue($node)
{
    if ('lit' === $node[0] && null === $node[1]) {
        return 'None';
    }

    return 'Some(' . rustOf($node) . '.into())';
}

function optHeaders($node)
{
    if ('lit' === $node[0] && null === $node[1]) {
        return 'None';
    }
    if ('array' === $node[0]) {
        $items = array_map(static function ($it) {
            return rustStr($it[1][1]) . '.to_string()';
        }, $node[1]);

        return 'Some(HeaderMatcher::Contains(vec![' . implode(', ', $items) . ']))';
    }

    throw new RuntimeException('unsupported headers expectation');
}

function optBase($node)
{
    if (null === $node || ('lit' === $node[0] && null === $node[1])) {
        return 'None';
    }
    $r = rustOf($node);

    return 'mock_url()' === $r ? 'Some(mock_url().as_str())' : 'Some(' . $r . ')';
}

function boolOf($node)
{
    return ($node && 'lit' === $node[0] && true === $node[1]) ? 'true' : 'false';
}

$NULL = ['lit', null];
$FALSE = ['lit', false];

function emitHelperCall($name, $args)
{
    global $NULL, $FALSE;
    $a = static function ($i, $default) use ($args) {
        return $args[$i] ?? $default;
    };
    switch ($name) {
        case 'expectsRequest':
            if (2 === count($args)) {
                return 't.expects_request(' . rustOf($args[0]) . ', ' . rustOf($args[1]) . ');';
            }

            return 't.expects_request_with(' . rustOf($args[0]) . ', ' . rustOf($args[1]) . ', ' . optValue($a(2, $NULL)) . ', ' . optHeaders($a(3, $NULL)) . ', ' . boolOf($a(4, $FALSE)) . ', ' . optBase($a(5, $NULL)) . ');';

        case 'expectsRequestStream':
            return 't.expects_request_stream(' . rustOf($args[0]) . ', ' . rustOf($args[1]) . ', ' . optValue($a(2, $NULL)) . ', ' . optHeaders($a(3, $NULL)) . ', ' . boolOf($a(4, $FALSE)) . ', ' . optBase($a(5, $NULL)) . ');';

        case 'stubRequest':
            $response = $a(5, ['array', []]);
            $rcode = $a(6, ['num', '200']);

            return 't.stub_request(' . rustOf($args[0]) . ', ' . rustOf($args[1]) . ', ' . optValue($a(2, $NULL)) . ', ' . optHeaders($a(3, $NULL)) . ', ' . boolOf($a(4, $FALSE)) . ', ' . rustOf($response) . ', ' . rustOf($rcode) . ', ' . optBase($a(7, $NULL)) . ');';
    }

    throw new RuntimeException('unknown helper ' . $name);
}

/**
 * The Rust name of a service method: PHP's `all` is `list` and `allFoo` is
 * `list_foo` (as in tools/generate.php).
 */
function serviceMethodName($php)
{
    if ('all' === $php) {
        return 'list';
    }
    if (preg_match('/^all([A-Z].*)$/', $php, $m)) {
        return 'list_' . snake($m[1]);
    }

    return snake($php);
}

/**
 * Whether the Rust method takes the parameters as an argument: POST methods
 * and list/search methods do; for the others they are set with `.params()`.
 * (The rule of tools/generate.php, read off the PHP method body.)
 */
function takesParams(ReflectionMethod $method)
{
    $lines = file($method->getFileName());
    $src = implode('', array_slice($lines, $method->getStartLine() - 1, $method->getEndLine() - $method->getStartLine() + 1));
    if (!preg_match_all('/\$this->(request|requestCollection|requestSearchResult|requestStream|requestConnect)\(\s*\'(\w+)\'/', $src, $mm, PREG_SET_ORDER)) {
        throw new RuntimeException('cannot tell how ' . $method->class . '::' . $method->getName() . ' sends its request');
    }
    $shapes = array_unique(array_map(static fn ($m) => ('post' === $m[2] || in_array($m[1], ['requestCollection', 'requestSearchResult'], true)) ? 'y' : 'n', $mm));
    if (1 !== count($shapes)) {
        throw new RuntimeException('ambiguous request shape in ' . $method->class . '::' . $method->getName());
    }

    return 'y' === $shapes[0];
}

function isNullNode($node)
{
    return null === $node || ('lit' === $node[0] && null === $node[1]);
}

/** PHP `$opts` as builder calls: one method per known key. */
function optsCalls($node)
{
    if (isNullNode($node)) {
        return '';
    }
    if ('array' !== $node[0]) {
        return '.options(' . rustOf($node) . ')';
    }
    $out = '';
    foreach ($node[1] as [$k, $v]) {
        $key = (null !== $k && 'lit' === $k[0]) ? $k[1] : null;
        if (in_array($key, ['idempotency_key', 'stripe_account', 'stripe_context', 'stripe_version', 'api_key', 'api_base'], true) && 'lit' === $v[0] && is_string($v[1])) {
            $out .= ".{$key}(" . rustStr($v[1]) . ')';
        } elseif ('max_network_retries' === $key && 'num' === $v[0]) {
            $out .= ".max_network_retries({$v[1]})";
        } else {
            return '.options(' . rustOf($node) . ')';
        }
    }

    return $out;
}

// Resolves `$this->client->v1->quotes->pdf(...)` against the real PHP client
// and emits the Rust builder chain: IDs (and the parameters, where the Rust
// method takes them) as arguments, the rest as builder calls.
function emitServiceCall($chain, $unwrap = true)
{
    [, $base, $steps] = $chain;
    if ('$this' !== $base) {
        throw new RuntimeException('unexpected chain base ' . $base);
    }
    $clientProp = array_shift($steps);
    $rust = 'client' === $clientProp[1] ? 'client' : ('v2Client' === $clientProp[1] ? 'v2_client' : null);
    if (null === $rust) {
        throw new RuntimeException('unexpected client ' . $clientProp[1]);
    }
    $obj = new Stripe\StripeClient('sk_test_123');
    foreach ($steps as $step) {
        if ('prop' === $step[0]) {
            $obj = $obj->{$step[1]};
            if (null === $obj) {
                throw new RuntimeException('unknown service property ' . $step[1]);
            }
            $rust .= '.' . snake($step[1]) . '()';

            continue;
        }
        if ('call' !== $step[0]) {
            throw new RuntimeException('unexpected step in service chain');
        }
        $method = new ReflectionMethod($obj, $step[1]);
        $name = serviceMethodName($step[1]);
        $takesParams = takesParams($method);
        $args = [];
        $builder = '';
        foreach ($method->getParameters() as $idx => $param) {
            $given = $step[2][$idx] ?? null;
            if (null === $given && !$param->isOptional()) {
                throw new RuntimeException('missing required argument ' . $param->getName());
            }
            $pname = $param->getName();
            if ('params' === $pname) {
                global $typed;
                if ($takesParams) {
                    $args[] = null === $given ? '()' : (null !== $typed ? $typed->params($method, $given) : rustOf($given));
                } elseif (!isNullNode($given) && ['array', []] !== $given) {
                    // (An explicit `[]` is "no parameters", like null: the
                    // requestor sends the same request for both.)
                    $builder .= '.params(' . (null !== $typed ? $typed->params($method, $given) : rustOf($given)) . ')';
                }
            } elseif ('opts' === $pname) {
                $builder .= optsCalls($given);
            } elseif (isNullNode($given)) {
                // `$client->accounts->retrieve()`: the only optional ID.
                if (Stripe\Service\AccountService::class !== $method->class || 'retrieve' !== $step[1]) {
                    throw new RuntimeException('unexpected null argument ' . $pname . ' of ' . $method->class . '::' . $step[1]);
                }
                $name = 'retrieve_current';
            } else {
                $args[] = rustOf($given);
            }
        }
        $rust .= '.' . $name . '(' . implode(', ', $args) . ')' . $builder . '.await' . ($unwrap ? '.unwrap()' : '');
    }

    return $rust;
}

function emitAssert($args)
{
    $class = rustClass($args[0][1]);
    [, $base, $steps] = $args[1];
    $subject = ltrim($base, '$');
    if (empty($steps)) {
        return "assert!({$subject}.is::<{$class}>());";
    }
    // $result->data[0]
    foreach ($steps as $step) {
        if ('prop' === $step[0]) {
            $subject .= '[' . rustStr($step[1]) . ']';
        } elseif ('index' === $step[0]) {
            $subject .= '[' . $step[1][1] . ']';
        } else {
            throw new RuntimeException('unexpected step in assertion subject');
        }
    }

    return "assert!({$subject}.as_object().unwrap().is::<{$class}>());";
}

// -- driver -----------------------------------------------------------------

$p = new Parser($tokens);
$tests = [];
while (null !== $p->peek()) {
    if (!($p->is(T_PUBLIC) && $p->is(T_FUNCTION, 1))) {
        $p->next();

        continue;
    }
    $p->next();
    $p->next();
    $name = $p->next()[1];
    $p->expect('(');
    $p->expect(')');
    $p->expect('{');
    $lines = [];
    $usesResult = false;
    while (!$p->is('}')) {
        if ($p->is(T_VARIABLE) && '$result' === $p->peek()[1] && $p->is('=', 1)) {
            $p->next();
            $p->next();
            $lines[] = ['result', emitServiceCall($p->expr())];
        } elseif ($p->is(T_VARIABLE) && '$this' === $p->peek()[1]) {
            $chain = $p->chain();
            $call = $chain[2][0];
            if ('prop' === $call[0]) {
                // A service call whose result is discarded.
                $lines[] = ['stmt', emitServiceCall($chain) . ';'];
            } else {
                $lines[] = ['stmt', emitHelperCall($call[1], $call[2])];
            }
        } elseif ($p->is(T_TRY)) {
            // try { <service call>; } catch (Exception\FooException $e) { }
            $p->next();
            $p->expect('{');
            $call = emitServiceCall($p->chain(), false);
            $p->expect(';');
            $p->expect('}');
            $p->expect(T_CATCH);
            $p->expect('(');
            $exception = $p->next()[1];
            $p->expect(T_VARIABLE);
            $p->expect(')');
            $p->expect('{');
            $p->expect('}');
            $kind = preg_replace('/Exception$/', '', str_replace(['Exception\\', '\\'], '', $exception));
            $lines[] = ['stmt', "let err = {$call}.expect_err(\"expected the request to fail\");"];
            $lines[] = ['stmt', "assert!(err.is_api(stripe::ApiErrorKind::{$kind}), \"unexpected error: {err:?}\");"];

            continue;
        } elseif (($p->is(T_STRING) && 'self' === $p->peek()[1]) || $p->is(T_STATIC)) {
            $p->next();
            $p->expect(T_DOUBLE_COLON);
            $fn = $p->next()[1];
            $args = $p->args();
            if ('assertInstanceOf' !== $fn) {
                throw new RuntimeException('unknown assertion ' . $fn);
            }
            $usesResult = true;
            $lines[] = ['stmt', emitAssert($args)];
        } else {
            $tok = $p->peek();

            throw new RuntimeException('unexpected statement start `' . $p->text($tok) . '` in ' . $name);
        }
        $p->expect(';');
    }
    $p->expect('}');
    if (0 === strpos($name, 'test')) {
        if (null !== $typed && !$typed->endTest($name)) {
            continue; // no parameters in this example
        }
        $tests[] = [$name, $lines, $usesResult];
    }
}
if (null !== $typed) {
    $out = $typed->header();
} else {
$out = <<<'RS'
// File generated by tools/transpile_generated_examples.php from stripe-php's
// tests/Stripe/GeneratedExamplesTest.php (itself generated from Stripe's
// OpenAPI spec). Do not edit by hand.
#![allow(unused_variables)]

mod common;
use common::{HeaderMatcher, TestHelper, mock_url};
use stripe::{StripeClient, json};

/// The port of `setUpService`: a client pointed at stripe-mock and a client
/// with the default bases (used with stubbed v2 requests).
fn clients() -> (StripeClient, StripeClient) {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url(), "files_base": mock_url()})).unwrap();
    let v2_client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();
    (client, v2_client)
}

RS;
}

foreach ($tests as [$name, $lines, $usesResult]) {
    $out .= "#[tokio::test]\nasync fn " . snake($name) . "() {\n";
    $out .= "    let t = TestHelper::set_up();\n";
    $out .= "    let (client, v2_client) = clients();\n";
    foreach ($lines as [$kind, $code]) {
        if ('result' === $kind) {
            $out .= '    let ' . ($usesResult ? 'result' : '_result') . " = {$code};\n";
        } else {
            $out .= "    {$code}\n";
        }
    }
    $out .= "}\n\n";
}

echo rtrim($out) . "\n";
fwrite(STDERR, count($tests) . " tests transpiled\n");
if (null !== $typed) {
    fwrite(STDERR, $typed->summary());
}
