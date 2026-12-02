<?php

/**
 * Typed request parameters: the shape table and the Rust emitter.
 *
 * Used by the typed-params section of tools/generate.php (which writes
 * `src/generated/params/`) and by tools/transpile_generated_examples.php
 * (which writes `tests/generated_params_test.rs` from the same table).
 * Requires tools/docblock_types.php and a loaded stripe-php (`init.php`).
 * This file only declares classes; it has no side effects.
 *
 * Source: the array shape of the `$params` argument in the docblock of every
 * service method,
 *
 *   @param null|array{customer: string, items?: array{price?: string}[], ...} $params
 *
 * Naming (one scheme, no exceptions):
 *
 *   module   the accessor chain that reaches the service from the client:
 *            `$client->checkout->sessions` is `stripe::params::checkout::sessions`
 *   struct   the Rust method name in CamelCase: `create` is `Create`,
 *            `list_line_items` is `ListLineItems`
 *   nested   the parent's name followed by the key in CamelCase:
 *            `Create` + `items` is `CreateItems`
 *   union    of one shape and a scalar: the shape keeps the nested name and
 *            the enum is `<nested>OrString` / `<nested>OrInt`; of several
 *            shapes: the enum has the nested name and the shapes add the
 *            variant name
 *   enum     of a string field with class constants on the returned
 *            resource: `<Resource><Key>` (`SubscriptionCollectionMethod`),
 *            one per service module
 *
 * A name that is already taken in its module (method names are reserved
 * first, then types are named in method order) gets the suffix `Field`, then
 * `Field2`, ...; every such case is listed in the manifest.
 *
 * A plan is plain arrays:
 *
 *   type   ['k' => 'str' | 'int' | 'float' | 'bool' | 'file']
 *          ['k' => 'value', 'why' => string]
 *          ['k' => 'enum', 'name' => string, 'variants' => [api value => Variant]]
 *          ['k' => 'struct', 'name' => string, 'fields' => [field, ...]]
 *          ['k' => 'list', 'of' => type]
 *          ['k' => 'map', 'of' => type, 'null_values' => bool]
 *          ['k' => 'union', 'name' => string, 'support' => bool, 'variants' => [[Variant, type], ...]]
 *   field  ['key', 'ident', 'optional' => bool, 'nullable' => bool, 'ty' => type]
 */
class ParamsPlanner
{
    public const KEYWORDS = ['as', 'async', 'await', 'box', 'break', 'const', 'continue', 'crate', 'dyn', 'else', 'enum', 'extern', 'false', 'fn', 'for', 'gen', 'if', 'impl', 'in', 'let', 'loop', 'match', 'mod', 'move', 'mut', 'pub', 'ref', 'return', 'self', 'static', 'struct', 'super', 'trait', 'true', 'try', 'type', 'unsafe', 'use', 'where', 'while', 'yield', 'abstract', 'become', 'do', 'final', 'macro', 'override', 'priv', 'typeof', 'unsized', 'virtual'];

    /** Setter names that would hide a method every params struct has. */
    public const RESERVED_METHODS = ['new', 'clone', 'default', 'fmt', 'serialize', 'to_value', 'into_value', 'into', 'from', 'eq', 'ne'];

    /**
     * Shapes stripe-php does not document (`@param null|array $params`) but
     * that typed parameters are wanted for. From the API reference.
     */
    public const SHAPE_OVERRIDES = [
        'Stripe\Service\FileService::create' => 'array{expand?: string[], file: FILE, file_link_data?: array{create: bool, expires_at?: int, metadata?: null|array<string, string>}, purpose: string}',
    ];

    /** Variant names of unions of several shapes: field key => [distinguishing required key => variant]. */
    public const UNION_VARIANTS = [
        'external_account' => ['account_number' => 'BankAccount', 'exp_month' => 'Card', 'token' => 'Token'],
    ];

    /** module path ('checkout/sessions') => module plan. */
    public $modules = [];
    /** service class => module path. */
    public $moduleOf = [];
    public $notes = ['value' => [], 'renamed' => [], 'untyped' => [], 'override' => [], 'setter' => [], 'union' => []];
    public $counts = ['methods' => 0, 'structs' => 0, 'aliases' => 0, 'top' => 0, 'enums' => 0, 'enum_fields' => 0, 'unions' => 0, 'fields' => 0, 'nullable' => 0, 'value' => 0, 'no_shape' => 0];

    private $taken = [];
    private $current;
    private $enumCache = [];

    public static function snake($s)
    {
        $s = preg_replace('/([a-z0-9])([A-Z])/', '$1_$2', $s);
        $s = preg_replace('/([A-Z]+)([A-Z][a-z])/', '$1_$2', $s);

        return strtolower($s);
    }

    public static function ident($s)
    {
        $s = self::snake(ltrim($s, '_'));

        return in_array($s, self::KEYWORDS, true) ? $s . '_' : $s;
    }

    public static function camel($s)
    {
        return implode('', array_map('ucfirst', preg_split('/[^a-zA-Z0-9]+/', strtolower($s), -1, PREG_SPLIT_NO_EMPTY)));
    }

    /** The Rust name of a service method (as in tools/generate.php). */
    public static function methodName($php)
    {
        if ('all' === $php) {
            return 'list';
        }
        if (preg_match('/^all([A-Z].*)$/', $php, $m)) {
            return 'list_' . self::ident($m[1]);
        }

        return self::ident($php);
    }

    /** Service class => accessor chain from the client, shortest first (breadth-first). */
    public static function accessorPaths()
    {
        $paths = [];
        $queue = [['Stripe\Service\CoreServiceFactory', []]];
        $seen = [];
        while ($queue) {
            [$cls, $path] = array_shift($queue);
            if (isset($seen[$cls])) {
                continue;
            }
            $seen[$cls] = true;
            $rc = new ReflectionClass($cls);
            if (!$rc->hasProperty('classMap')) {
                continue;
            }
            $p = $rc->getProperty('classMap');
            $p->setAccessible(true);
            foreach ($p->getValue() as $prop => $target) {
                $sub = array_merge($path, [self::ident($prop)]);
                $paths[$target] ??= $sub;
                $queue[] = [$target, $sub];
            }
        }

        return $paths;
    }

    public function __construct()
    {
        $paths = self::accessorPaths();
        // Deterministic: by module path.
        uasort($paths, static fn ($a, $b) => strcmp(implode('/', $a), implode('/', $b)));
        foreach ($paths as $cls => $path) {
            $rc = new ReflectionClass($cls);
            $methods = [];
            foreach ($rc->getMethods(ReflectionMethod::IS_PUBLIC) as $m) {
                if ($m->getDeclaringClass()->getName() !== $cls || $m->getFileName() !== $rc->getFileName() || $m->isConstructor()) {
                    continue;
                }
                $hasParams = false;
                foreach ($m->getParameters() as $p) {
                    $hasParams = $hasParams || 'params' === $p->getName();
                }
                if ($hasParams) {
                    $methods[self::methodName($m->getName())] = $m;
                }
            }
            if (!$methods) {
                continue;
            }
            ksort($methods, SORT_STRING);
            $this->planModule($cls, $path, $methods);
        }
    }

    private function planModule($cls, array $path, array $methods)
    {
        $key = implode('/', $path);
        $this->moduleOf[$cls] = $key;
        $this->taken = [];
        $this->current = ['service' => $cls, 'path' => $path, 'methods' => [], 'defs' => []];
        $accessor = 'client.' . implode('', array_map(static fn ($p) => $p . '().', $path));
        $shapes = [];
        foreach ($methods as $rust => $m) {
            $id = $cls . '::' . $m->getName();
            $raw = null;
            if (isset(self::SHAPE_OVERRIDES[$id])) {
                $raw = self::SHAPE_OVERRIDES[$id];
                $this->notes['override'][] = "{$id}: no shape in the docblock; typed from the API reference";
            } elseif (preg_match('/^\s*\*\s*@param\s+(.*)\s\$params\b/m', (string) $m->getDocComment(), $mm)) {
                $raw = $mm[1];
            }
            $type = null;
            if (null !== $raw) {
                [$type, $tail] = DocTypeParser::parsePrefix($raw);
                if ('' !== trim($tail)) {
                    throw new RuntimeException("{$id}: cannot parse the \$params type");
                }
            }
            if (null === $type || 'shape' !== $type['k']) {
                ++$this->counts['no_shape'];
                $this->notes['untyped'][] = "{$accessor}{$rust}  ({$id}: `" . trim((string) $raw) . '`)';
                $this->current['methods'][$m->getName()] = ['rust' => $rust, 'struct' => null];

                continue;
            }
            $shapes[$rust] = [$m, $type];
            $this->taken[self::camel($rust)] = true;
        }
        foreach ($shapes as $rust => [$m, $type]) {
            $name = self::camel($rust);
            $struct = $this->planStruct($type, $name, "{$accessor}{$rust}", "Parameters of `{$accessor}{$rust}()`.", $this->resourceEnums($m));
            ++$this->counts['methods'];
            ++$this->counts['top'];
            $this->current['methods'][$m->getName()] = ['rust' => $rust, 'struct' => $struct];
        }
        $this->modules[$key] = $this->current;
    }

    private function unique($name, $what)
    {
        if (!isset($this->taken[$name])) {
            $this->taken[$name] = true;

            return $name;
        }
        for ($i = 1;; ++$i) {
            $cand = $name . 'Field' . (1 === $i ? '' : $i);
            if (!isset($this->taken[$cand])) {
                $this->taken[$cand] = true;
                $this->notes['renamed'][] = 'stripe::params::' . implode('::', $this->current['path']) . "::{$cand}  ({$what}; `{$name}` is taken)";

                return $cand;
            }
        }
    }

    /** The class a service method returns (the element class for lists), or null. */
    private function returnClass(ReflectionMethod $m)
    {
        if (!preg_match('/@return\s+(\S+)/', (string) $m->getDocComment(), $mm)) {
            return null;
        }

        try {
            [$t] = DocTypeParser::parsePrefix($mm[1]);
        } catch (DocTypeError $e) {
            return null;
        }
        if ('generic' === $t['k'] && 1 === count($t['args'])) {
            $t = $t['args'][0];
        }
        if ('name' !== $t['k']) {
            return null;
        }
        $cls = ltrim($t['name'], '\\');

        return class_exists($cls) && is_subclass_of($cls, 'Stripe\StripeObject') ? $cls : null;
    }

    /**
     * Enums for the top-level string parameters of a method: the string
     * constants of the returned resource, grouped by the property whose name
     * they are prefixed with (the rule of the typed accessors:
     * `Subscription::COLLECTION_METHOD_SEND_INVOICE` belongs to
     * `collection_method`). Returns [key => enum type].
     */
    private function resourceEnums(ReflectionMethod $m)
    {
        $cls = $this->returnClass($m);
        if (null === $cls) {
            return [];
        }
        if (!isset($this->enumCache[$cls])) {
            $rc = new ReflectionClass($cls);
            $props = [];
            foreach (docProperties($rc->getDocComment()) as $p) {
                $props[$p['name']] = $p['type'];
            }
            $groups = [];
            foreach ($rc->getReflectionConstants() as $c) {
                $value = $c->getValue();
                $const = $c->getName();
                if (!$c->isPublic() || !is_string($value) || 'OBJECT_NAME' === $const || str_starts_with($const, 'PATH_')) {
                    continue;
                }
                $best = null;
                foreach ($props as $pn => $pt) {
                    if ('object' !== $pn && str_starts_with($const, strtoupper($pn) . '_') && (null === $best || strlen($pn) > strlen($best))) {
                        $best = $pn;
                    }
                }
                if (null === $best || null === $props[$best] || 'name' !== $props[$best]['k'] || 'string' !== $props[$best]['name']) {
                    continue;
                }
                $suffix = substr($const, strlen($best) + 1);
                if (strtolower($suffix) !== preg_replace('/[^a-z0-9]+/', '_', strtolower($value))) {
                    continue;
                }
                $groups[$best][$value] ??= $suffix;
            }
            $this->enumCache[$cls] = $groups;
        }
        $short = substr($cls, strrpos($cls, '\\') + 1);
        $out = [];
        foreach ($this->enumCache[$cls] as $pn => $values) {
            $out[$pn] = ['resource' => $cls, 'base' => $short . self::camel($pn), 'values' => $values];
        }

        return $out;
    }

    private function enumType(array $spec, $key)
    {
        $id = $spec['resource'] . '.' . $key;
        if (isset($this->current['enums'][$id])) {
            return $this->current['enums'][$id];
        }
        $name = $this->unique($spec['base'], "enum of the `{$key}` parameter");
        $variants = [];
        $used = ['Other' => true];
        foreach ($spec['values'] as $value => $suffix) {
            $variant = self::camel($suffix);
            if (preg_match('/^\d/', $variant)) {
                $variant = 'V' . $variant;
            }
            if ('Self' === $variant) {
                $variant = 'Self_';
            }
            if ('Other' === $variant) {
                $variant = 'OtherValue';
            }
            while (isset($used[$variant])) {
                $variant .= '_';
            }
            $used[$variant] = true;
            $variants[$value] = $variant;
        }
        $short = substr($spec['resource'], strrpos($spec['resource'], '\\') + 1);
        $ty = ['k' => 'enum', 'name' => $name, 'variants' => $variants];
        $this->current['defs'][] = ['kind' => 'enum', 'name' => $name, 'variants' => $variants, 'doc' => "Values of the `{$key}` parameter (the `{$short}::" . strtoupper($key) . '_*` constants).'];
        $this->current['enums'][$id] = $ty;
        ++$this->counts['enums'];

        return $ty;
    }

    /**
     * @param null|array $enums enums of the top-level keys of a method's
     *                          struct; null for a nested shape. A nested
     *                          shape that repeats an earlier nested shape of
     *                          its module becomes a type alias of it (and so
     *                          do the shapes nested in it).
     */
    private function planStruct(array $shape, $name, $where, $doc, $enums = null)
    {
        if (null === $enums) {
            $sig = json_encode($shape);
            if (isset($this->current['shapes'][$sig])) {
                $first = $this->current['shapes'][$sig];
                $this->current['defs'][] = ['kind' => 'alias', 'name' => $name, 'target' => $first['name'], 'doc' => $doc];
                ++$this->counts['aliases'];
                $this->aliasChildren($shape, $name, $where);

                // Referred to by its own name wherever it is used.
                return ['k' => 'struct', 'name' => $name, 'fields' => $first['fields']];
            }
        }
        $enums ??= [];
        // Reserve the slot so that the struct is emitted before its children.
        $slot = count($this->current['defs']);
        $this->current['defs'][] = null;
        $fields = [];
        $idents = [];
        foreach ($shape['fields'] as $key => $f) {
            if (!preg_match('/^[a-z_][a-z0-9_]*$/', $key)) {
                throw new RuntimeException("{$where}: unsupported key `{$key}`");
            }
            $t = $f['type'];
            $ident = self::ident($key);
            $setter = $ident;
            if ($f['optional'] && in_array($ident, self::RESERVED_METHODS, true)) {
                $setter = $ident . '_';
                $this->notes['setter'][] = "{$where}.{$key}: the setter is `{$setter}()`";
            }
            $idents[$setter] = true;
            $nullable = !empty($t['nullable']);
            if (isset($enums[$key]) && 'name' === $t['k'] && 'string' === $t['name']) {
                $ty = $this->enumType($enums[$key], $key);
                ++$this->counts['enum_fields'];
            } else {
                $ty = $this->planType($t, $name . self::camel($key), "{$where}.{$key}", $key, $name);
            }
            $fields[] = ['key' => $key, 'ident' => $ident, 'setter' => $setter, 'optional' => $f['optional'], 'nullable' => $nullable, 'ty' => $ty];
            ++$this->counts['fields'];
            $this->counts['nullable'] += $nullable ? 1 : 0;
        }
        foreach ($fields as $f) {
            if ($f['nullable'] && $f['optional'] && isset($idents['unset_' . $f['ident']])) {
                throw new RuntimeException("{$where}: `unset_{$f['ident']}` is both a key and the unset method of `{$f['key']}`");
            }
        }
        $struct = ['k' => 'struct', 'name' => $name, 'fields' => $fields];
        $this->current['defs'][$slot] = ['kind' => 'struct', 'name' => $name, 'fields' => $fields, 'doc' => $doc];
        ++$this->counts['structs'];
        if (isset($sig)) {
            $this->current['shapes'][$sig] = $struct;
        }

        return $struct;
    }

    /** Names (as aliases) the shapes nested in a shape that is itself an alias. */
    private function aliasChildren(array $t, $base, $where)
    {
        switch ($t['k']) {
            case 'shape':
                foreach ($t['fields'] as $key => $f) {
                    $this->aliasChild($f['type'], $base . self::camel($key), "{$where}.{$key}", $key, $base);
                }

                break;
        }
    }

    private function aliasChild(array $t, $base, $where, $key, $parent)
    {
        switch ($t['k']) {
            case 'list':
                $this->aliasChild($t['of'], $base, $where, $key, $parent);

                break;

            case 'generic':
                foreach ($t['args'] as $a) {
                    $this->aliasChild($a, $base, $where, $key, $parent);
                }

                break;

            case 'shape':
            case 'union':
                // Planned again: every shape in it is known, so only aliases
                // (and, for a union, its enum) are added.
                $before = $this->counts;
                $this->planType($t, $base, $where, $key, $parent);
                $this->counts['fields'] = $before['fields'];
                $this->counts['nullable'] = $before['nullable'];

                break;

            case 'name':
                // For the manifest: a key typed as `Value` is listed at every path.
                $this->planType($t, $base, $where, $key, $parent);

                break;
        }
    }

    private static function isName($t, $name)
    {
        return 'name' === $t['k'] && $name === $t['name'];
    }

    private static function isRange($t)
    {
        if ('shape' !== $t['k'] || ['gt', 'gte', 'lt', 'lte'] !== array_keys($t['fields'])) {
            return false;
        }
        foreach ($t['fields'] as $f) {
            if (!$f['optional'] || !self::isName($f['type'], 'int') || !empty($f['type']['nullable'])) {
                return false;
            }
        }

        return true;
    }

    private function value($where, $why)
    {
        $this->notes['value'][] = "{$where}: {$why}";
        ++$this->counts['value'];

        return ['k' => 'value', 'why' => $why];
    }

    /**
     * @param string $base  name for a struct/union this type needs
     * @param string $where path for messages
     * @param string $key   the field key the type belongs to
     * @param string $parent name of the enclosing struct
     */
    private function planType(array $t, $base, $where, $key, $parent)
    {
        switch ($t['k']) {
            case 'name':
                switch ($t['name']) {
                    case 'string': return ['k' => 'str'];
                    case 'int': return ['k' => 'int'];
                    case 'float': return ['k' => 'float'];
                    case 'bool': return ['k' => 'bool'];
                    case 'FILE': return ['k' => 'file'];
                }

                return $this->value($where, "documented as `{$t['name']}`");

            case 'list':
                if (!empty($t['of']['nullable']) || 'list' === $t['of']['k']) {
                    return $this->value($where, 'a list of nullable values or of lists');
                }

                return ['k' => 'list', 'of' => $this->planType($t['of'], $base, $where . '[]', $key, $parent)];

            case 'generic':
                if ('array' !== $t['name'] || 2 !== count($t['args']) || !self::isName($t['args'][0], 'string')) {
                    return $this->value($where, 'an unsupported generic type');
                }
                $of = $t['args'][1];

                return ['k' => 'map', 'of' => $this->planType($of, $base, $where . '{}', $key, $parent), 'null_values' => !empty($of['nullable'])];

            case 'shape':
                return $this->planStruct($t, $this->unique($base, "`{$key}` of `{$parent}`"), $where, "`{$key}` of [`{$parent}`].");

            case 'union':
                return $this->planUnion($t, $base, $where, $key, $parent);
        }

        throw new RuntimeException("{$where}: unknown docblock type");
    }

    private function planUnion(array $t, $base, $where, $key, $parent)
    {
        $shapes = [];
        $scalars = [];
        foreach ($t['of'] as $m) {
            if ('shape' === $m['k']) {
                $shapes[] = $m;
            } elseif ('name' === $m['k'] && in_array($m['name'], ['string', 'int', 'bool'], true)) {
                $scalars[] = $m['name'];
            } else {
                return $this->value($where, 'a union this generator has no enum for');
            }
        }
        sort($scalars);
        $scalarVariant = ['string' => ['String', ['k' => 'str']], 'int' => ['Int', ['k' => 'int']], 'bool' => ['Bool', ['k' => 'bool']]];
        if (!$shapes) {
            if (['int', 'string'] === $scalars) {
                return ['k' => 'union', 'name' => 'IntOrString', 'support' => true, 'variants' => [$scalarVariant['int'], $scalarVariant['string']]];
            }
            if (['bool', 'string'] === $scalars) {
                return ['k' => 'union', 'name' => 'BoolOrString', 'support' => true, 'variants' => [$scalarVariant['bool'], $scalarVariant['string']]];
            }

            return $this->value($where, 'a union this generator has no enum for');
        }
        if (1 === count($shapes) && ['int'] === $scalars && self::isRange($shapes[0])) {
            $range = ['k' => 'struct', 'name' => 'RangeQuery', 'support' => true, 'fields' => []];
            foreach (['gt', 'gte', 'lt', 'lte'] as $k) {
                $range['fields'][] = ['key' => $k, 'ident' => $k, 'setter' => $k, 'optional' => true, 'nullable' => false, 'ty' => ['k' => 'int']];
            }

            return ['k' => 'union', 'name' => 'IntOrRange', 'support' => true, 'variants' => [['Int', ['k' => 'int']], ['Range', $range]]];
        }
        if (1 !== count($scalars)) {
            return $this->value($where, 'a union this generator has no enum for');
        }
        $variants = [];
        if (1 === count($shapes)) {
            // The shape keeps the natural name; the enum is `<name>Or<Scalar>`.
            $struct = $this->planStruct($shapes[0], $this->unique($base, "`{$key}` of `{$parent}`"), $where, "`{$key}` of [`{$parent}`], as an object.");
            $name = $this->unique($struct['name'] . 'Or' . $scalarVariant[$scalars[0]][0], "union of `{$key}` of `{$parent}`");
            $variants[] = ['Object', $struct];
        } else {
            $name = $this->unique($base, "`{$key}` of `{$parent}`");
            // Name each shape after its first required key the other shapes do not require.
            $required = array_map(static fn ($s) => array_keys(array_filter($s['fields'], static fn ($f) => !$f['optional'])), $shapes);
            foreach ($shapes as $i => $shape) {
                $others = [];
                foreach ($required as $j => $r) {
                    if ($j !== $i) {
                        $others = array_merge($others, $r);
                    }
                }
                $own = array_values(array_diff($required[$i], $others));
                if (!$own) {
                    return $this->value($where, 'a union of shapes that their required keys do not tell apart');
                }
                $variant = self::UNION_VARIANTS[$key][$own[0]] ?? self::camel($own[0]);
                $struct = $this->planStruct($shape, $this->unique($name . $variant, "`{$key}` of `{$parent}`"), $where, "`{$key}` of [`{$parent}`]: the `{$variant}` form.");
                $variants[] = [$variant, $struct];
            }
        }
        $variants[] = $scalarVariant[$scalars[0]];
        $this->current['defs'][] = ['kind' => 'union', 'name' => $name, 'variants' => $variants, 'doc' => "`{$key}` of [`{$parent}`]: " . implode(' or ', array_map(static fn ($v) => 'struct' === $v[1]['k'] ? "[`{$v[1]['name']}`]" : 'a ' . strtolower($v[0]), $variants)) . '.'];
        $this->notes['union'][] = 'stripe::params::' . implode('::', $this->current['path']) . "::{$name}  ({$where})";
        ++$this->counts['unions'];

        return ['k' => 'union', 'name' => $name, 'support' => false, 'variants' => $variants];
    }

    // ------------------------------------------------------------ emitter

    /** The Rust type of a planned type, as written inside a params module. */
    public static function rustType(array $ty)
    {
        switch ($ty['k']) {
            case 'str': return 'String';
            case 'int': return 'i64';
            case 'float': return 'f64';
            case 'bool': return 'bool';
            case 'file': return 'crate::value::FileParam';
            case 'value': return 'crate::value::Value';
            case 'enum': return $ty['name'];
            case 'struct': return !empty($ty['support']) ? 'ps::' . $ty['name'] : $ty['name'];
            case 'union': return $ty['support'] ? 'ps::' . $ty['name'] : $ty['name'];
            case 'list': return 'Vec<' . self::rustType($ty['of']) . '>';
            case 'map':
                $of = self::rustType($ty['of']);

                return 'ps::StringMap<' . ($ty['null_values'] ? "Option<{$of}>" : $of) . '>';
        }

        throw new RuntimeException('unknown type kind ' . $ty['k']);
    }

    /** Field storage type (without the `Option` of an optional field). */
    private static function storage(array $f)
    {
        $t = self::rustType($f['ty']);
        if ('struct' === $f['ty']['k']) {
            $t = "Box<{$t}>";
        }

        return $f['nullable'] ? "ps::Nullable<{$t}>" : $t;
    }

    /** [argument type, conversion of `{v}` into the storage type without Nullable]. */
    private static function argument(array $ty)
    {
        switch ($ty['k']) {
            case 'int': return ['i64', '{v}'];
            case 'float': return ['f64', '{v}'];
            case 'bool': return ['bool', '{v}'];
            case 'struct': return [self::rustType($ty), 'Box::new({v})'];
            case 'list': return ['impl IntoIterator<Item = impl Into<' . self::rustType($ty['of']) . '>>', 'ps::list({v})'];
            case 'map':
                $of = self::rustType($ty['of']);

                return $ty['null_values']
                    ? ["impl IntoIterator<Item = (impl Into<String>, Option<impl Into<{$of}>>)>", 'ps::map_nullable({v})']
                    : ["impl IntoIterator<Item = (impl Into<String>, impl Into<{$of}>)>", 'ps::map({v})'];
        }

        return ['impl Into<' . self::rustType($ty) . '>', '{v}.into()'];
    }

    /** Rust source of one params module (without the file header). */
    public function emitModule($key)
    {
        $mod = $this->modules[$key];
        $out = '';
        foreach ($mod['defs'] as $def) {
            if ('enum' === $def['kind']) {
                $out .= "\ncrate::params_enum!(\n    /// {$def['doc']}\n    {$def['name']} {\n";
                foreach ($def['variants'] as $value => $variant) {
                    $out .= "        {$variant} = \"{$value}\",\n";
                }
                $out .= "    }\n);\n";
            } elseif ('union' === $def['kind']) {
                $out .= "\ncrate::params_union!(\n    /// {$def['doc']}\n    {$def['name']} {\n";
                foreach ($def['variants'] as [$variant, $ty]) {
                    $t = self::rustType($ty);
                    $out .= 'struct' === $ty['k'] ? "        boxed {$variant}({$t}),\n" : ('str' === $ty['k'] ? "        string {$variant}({$t}),\n" : "        plain {$variant}({$t}),\n");
                }
                $out .= "    }\n);\n";
            } elseif ('alias' === $def['kind']) {
                $out .= "\n/// {$def['doc']} The same shape as [`{$def['target']}`].\npub type {$def['name']} = {$def['target']};\n";
            } else {
                $out .= $this->emitStruct($def);
            }
        }

        return $out;
    }

    private function emitStruct(array $def)
    {
        $name = $def['name'];
        $required = array_values(array_filter($def['fields'], static fn ($f) => !$f['optional']));
        $out = "\n/// {$def['doc']}\n#[derive(Clone, Debug" . ($required ? '' : ', Default') . ")]\n#[non_exhaustive]\npub struct {$name} {\n";
        foreach ($def['fields'] as $f) {
            $s = self::storage($f);
            $out .= "    pub {$f['ident']}: " . ($f['optional'] ? "Option<{$s}>" : $s) . ",\n";
        }
        $out .= "}\nimpl {$name} {\n";
        if ($required) {
            $args = [];
            $inits = [];
            foreach ($def['fields'] as $f) {
                if ($f['optional']) {
                    $inits[] = "{$f['ident']}: None";

                    continue;
                }
                [$arg, $conv] = self::argument($f['ty']);
                $conv = str_replace('{v}', $f['ident'], $conv);
                if ($f['nullable']) {
                    // Required and nullable: `None` sends the empty value.
                    $arg = "Option<{$arg}>";
                    $conv = "match {$f['ident']} { Some({$f['ident']}) => ps::Nullable::Value({$conv}), None => ps::Nullable::Null }";
                }
                $args[] = "{$f['ident']}: {$arg}";
                $inits[] = $conv === $f['ident'] ? $f['ident'] : "{$f['ident']}: {$conv}";
            }
            $out .= "    #[inline]\n" . '    pub fn new(' . implode(', ', $args) . ") -> Self {\n        Self { " . implode(', ', $inits) . " }\n    }\n";
        } else {
            $out .= "    #[inline]\n    pub fn new() -> Self {\n        Self::default()\n    }\n";
        }
        foreach ($def['fields'] as $f) {
            if (!$f['optional']) {
                continue;
            }
            [$arg, $conv] = self::argument($f['ty']);
            $conv = str_replace('{v}', 'value', $conv);
            if ($f['nullable']) {
                $conv = "ps::Nullable::Value({$conv})";
            }
            $out .= "    #[inline]\n    pub fn {$f['setter']}(mut self, value: {$arg}) -> Self {\n        self.{$f['ident']} = Some({$conv});\n        self\n    }\n";
            if ($f['nullable']) {
                $out .= "    /// Sends `{$f['key']}` empty, which unsets it.\n    #[inline]\n    pub fn unset_{$f['ident']}(mut self) -> Self {\n        self.{$f['ident']} = Some(ps::Nullable::Null);\n        self\n    }\n";
            }
        }
        $out .= "}\nimpl serde::Serialize for {$name} {\n    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {\n        let " . ($def['fields'] ? 'mut ' : '') . "m = ps::begin(s)?;\n";
        foreach ($def['fields'] as $f) {
            $out .= '        ps::' . ($f['optional'] ? 'opt' : 'req') . "(&mut m, \"{$f['key']}\", &self.{$f['ident']})?;\n";
        }
        $out .= "        ps::end(m)\n    }\n}\nimpl ps::Params for {$name} {}\n";

        return $out;
    }

    /**
     * The files of `src/generated/params/`: [relative path => content].
     * A module with sub-modules is `<path>/mod.rs`, a leaf is `<path>.rs`.
     *
     * @param string $header the "generated, do not edit" line
     */
    public function files($header)
    {
        $children = ['' => []];
        foreach ($this->modules as $key => $mod) {
            if (!$mod['defs']) {
                continue;
            }
            $parts = explode('/', $key);
            for ($i = 0; $i < count($parts); ++$i) {
                $children[implode('/', array_slice($parts, 0, $i))][$parts[$i]] = true;
            }
        }
        $files = [];
        $all = array_unique(array_merge(array_keys($children), array_keys(array_filter($this->modules, static fn ($m) => (bool) $m['defs']))));
        sort($all, SORT_STRING);
        foreach ($all as $key) {
            $mods = array_keys($children[$key] ?? []);
            sort($mods, SORT_STRING);
            $out = $header . "\n";
            if ('' === $key) {
                $out .= "//! Typed request parameters, generated from the array shapes in the docblocks\n//! of stripe-php's service methods. See [`crate::params`].\n\n";
            } else {
                $path = explode('/', $key);
                $accessor = 'client.' . implode('.', array_map(static fn ($p) => $p . '()', $path));
                $out .= !empty($this->modules[$key]['defs']) ? "//! Parameters of the methods of `{$accessor}`.\n\n" : "//! Parameters of the services under `{$accessor}`.\n\n";
            }
            if (!empty($this->modules[$key]['defs'])) {
                $out .= "#![allow(unused_imports)]\nuse crate::params_support as ps;\n\n";
            }
            foreach ($mods as $mod) {
                $out .= "pub mod {$mod};\n";
            }
            if (!empty($this->modules[$key]['defs'])) {
                $out .= $this->emitModule($key);
            }
            $files[('' === $key ? '' : $key . '/') . ($mods || '' === $key ? 'mod.rs' : '')] = $out;
        }
        // Leaves: `a/b/` + '' becomes `a/b.rs`.
        $fixed = [];
        foreach ($files as $path => $content) {
            $fixed[str_ends_with($path, '/') ? substr($path, 0, -1) . '.rs' : $path] = $content;
        }

        return $fixed;
    }

    public function manifest()
    {
        $c = $this->counts;
        $man = "\n[typed parameters]\n";
        $man .= "  naming: stripe::params::<accessor chain of the service>::<Rust method name in CamelCase>\n";
        $man .= "    (client.checkout().sessions().create(..) takes stripe::params::checkout::sessions::Create);\n";
        $man .= "    a nested shape is <parent><Key> (CreateLineItems), a union of a shape and a scalar is <nested>OrString,\n";
        $man .= "    an enum from class constants is <Resource><Key> (SessionMode); a taken name gets the suffix `Field`\n";
        $man .= "  service methods with a params struct: {$c['methods']}\n";
        $man .= "  structs: {$c['structs']} ({$c['top']} for methods, " . ($c['structs'] - $c['top']) . " nested)\n";
        $man .= "  type aliases: {$c['aliases']} (a nested shape that repeats an earlier nested shape of its module)\n";
        $man .= "  fields: {$c['fields']} ({$c['nullable']} nullable, with an `unset_*` method; {$c['enum_fields']} typed with an enum; {$c['value']} typed as stripe::Value)\n";
        $man .= "  enums from class constants: {$c['enums']}\n";
        $man .= "  generated union enums: {$c['unions']} (plus the shared IntOrString, BoolOrString and IntOrRange)\n";
        $man .= "  service methods without a params struct: {$c['no_shape']}\n";
        $sections = [
            'value' => 'typed parameters: fields typed as stripe::Value',
            'override' => 'typed parameters: shapes that are not from a docblock',
            'union' => 'typed parameters: generated union enums',
            'renamed' => 'typed parameters: names changed to avoid a collision',
            'setter' => 'typed parameters: setters renamed (the key is the name of a method of every params struct)',
            'untyped' => 'typed parameters: service methods without a params struct (stripe-php documents no shape)',
        ];
        foreach ($sections as $k => $title) {
            $man .= "\n[{$title}: " . count($this->notes[$k]) . "]\n";
            foreach ($this->notes[$k] as $l) {
                $man .= "  {$l}\n";
            }
        }

        return $man;
    }
}
