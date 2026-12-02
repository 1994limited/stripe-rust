<?php

/**
 * Typed, read-only field accessors for the generated resource classes.
 *
 * Part of the RESOURCES section of tools/generate.php (which `require`s this
 * file and calls into `AccessorGenerator`). Uses the helpers of generate.php
 * (`rustTypePath`, `resolveClass`, `shortName`, `nsParts`, `snake`, `rstr`,
 * `rustClassName`, `rustStaticPath`) and tools/docblock_types.php.
 *
 * Source of the type information: the `@property` lines of the class
 * docblocks and the class constants of stripe-php.
 *
 * The rules (also in README.md, "Typed fields"):
 *
 *  - One inherent method per documented property, named after the property.
 *    A Rust keyword gets a trailing underscore (`type_()`).
 *  - A name that an existing method already has (an inherent method of the
 *    class, anything `StripeObject` offers through `Deref`, or a common std
 *    trait method) gets the suffix `_field` instead (`object_field()`), and
 *    is listed in MANIFEST.txt. A string `id` property gets no accessor of
 *    its own: `StripeObject::id()` already is that accessor.
 *  - Properties of a parent resource class are inherited (the PHP event
 *    classes extend `V2\Core\Event`).
 *  - Types:
 *      string                 Option<&str>, or Option<Enum> (see below)
 *      int / float / bool     Option<i64> / Option<f64> / Option<bool>
 *      SomeClass              Option<&SomeClass>
 *      StripeObject           Option<&StripeObject>; `metadata` is a Metadata
 *      Collection<X>          Option<&Collection<X>> (X = StripeObject for a union)
 *      (object{..}&StripeObject)   Option<&View>, a generated view type named
 *                             `<Class><Path>` with accessors for the fields
 *      string|X               Option<Expandable<'_, X>>
 *      string|X|Y|..          Option<Expandable<'_, StripeObject>>
 *      X|Y|..                 Option<&StripeObject>
 *      T[]                    Vec<&str>, Vec<i64>, Vec<&X>, Vec<&View>,
 *                             Vec<Expandable<'_, X>> ...
 *      anything else          Option<&Value> / &[Value], listed in MANIFEST.txt
 *  - Enums: class constants `<PROPERTY>_<SUFFIX>` whose value spells the
 *    suffix (`STATUS_PAST_DUE = 'past_due'`) and whose property is a string
 *    make a `typed_enum!` named `<Class><Property>` (`SubscriptionStatus`).
 *
 * Besides the code, the generator writes `accessor_sweep.rs`: one function
 * per class and view that calls every accessor, `include!`d by
 * tests/typed_accessors_sweep_test.rs.
 */
class AccessorGenerator
{
    /** Method names every accessor must stay clear of (see `reserved()`). */
    const STD_RESERVED = ['clone', 'clone_from', 'eq', 'ne', 'fmt', 'to_string', 'deref', 'deref_mut', 'into', 'try_into', 'from', 'try_from', 'as_ref', 'as_mut', 'borrow', 'borrow_mut', 'to_owned', 'type_id', 'hash', 'cmp', 'partial_cmp', 'default', 'drop', 'index', 'view', 'stripe_object', 'serialize', 'deserialize'];

    /** Classes whose inline object shapes get named view types; null = every class. */
    public $viewClasses;

    private $resources;
    /** Names reachable on every wrapper: `StripeObject` methods and std trait methods. */
    private $common = [];
    /** Methods of `api_resource_methods!`. */
    private $apiMethods = [];
    /** Type names in use, per module path ('' = root). */
    private $taken = [];
    /** Names of hand-written crate-root items. */
    private $crateNames = [];
    /** class => [property => plan]. */
    private $plans = [];
    /** class => Rust definitions (enums, views) emitted next to the class. */
    private $defs = [];
    /** class => enum plans by property. */
    private $enums = [];
    private $sweepFns = '';
    private $sweepEntries = [];
    /** Docblock class names that are not generated classes => number of properties. */
    private $unknownClasses = [];

    public $counts = ['classes' => 0, 'top' => 0, 'nested' => 0, 'enums' => 0, 'views' => 0, 'id' => 0, 'consts_unmatched' => 0, 'inherited' => 0];
    public $notes = ['renamed' => [], 'deprecated' => [], 'unparsed' => [], 'untyped' => [], 'enum' => [], 'noprops' => []];

    public function __construct($crate, array $resources, array $otherTypeNames, $viewClasses = null)
    {
        $this->resources = $resources;
        $this->viewClasses = $viewClasses;

        preg_match_all('/\bfn\s+(\w+)/', file_get_contents($crate . '/src/stripe_object.rs'), $m);
        $this->common = array_fill_keys(array_merge($m[1], self::STD_RESERVED), true);

        $helpers = file_get_contents($crate . '/src/resources_ext/helpers.rs');
        if (!preg_match('/macro_rules! api_resource_methods \{(.*?)\n\}\n/s', $helpers, $mm) || !preg_match_all('/\bfn\s+(\w+)/', $mm[1], $m)) {
            fwrite(STDERR, "cannot find the methods of api_resource_methods! in src/resources_ext/helpers.rs\n");

            exit(1);
        }
        $this->apiMethods = $m[1];

        preg_match_all('/\b[A-Z]\w*\b/', file_get_contents($crate . '/src/lib.rs'), $m);
        $this->crateNames = array_fill_keys($m[0], true);

        foreach (array_merge(array_keys($resources), $otherTypeNames) as $cls) {
            $this->taken[self::modOf($cls)][shortName($cls)] = true;
        }
        // Planning is a separate pass so that names do not depend on the
        // order in which classes are emitted, and parents are planned before
        // the classes that inherit their properties are written.
        foreach ($resources as $cls => $rc) {
            $this->plan($cls, $rc);
        }
    }

    private static function modOf($cls)
    {
        return implode('::', array_map('snake', nsParts($cls)));
    }

    private static function camel($s)
    {
        return implode('', array_map(static fn ($p) => ucfirst(strtolower($p)), preg_split('/[^A-Za-z0-9]+/', $s, -1, PREG_SPLIT_NO_EMPTY)));
    }

    /** Reserves a type name in the module of `$cls`; `$suffix` is appended until it is free. */
    private function typeName($cls, $base, $suffix, $what)
    {
        $mod = self::modOf($cls);
        $name = $base;
        while (isset($this->taken[$mod][$name]) || ('' === $mod && isset($this->crateNames[$name]))) {
            $name .= $suffix;
        }
        if ($name !== $base) {
            $this->notes['enum'][] = "{$what}: the name {$base} is taken, generated as {$name}";
        }
        $this->taken[$mod][$name] = true;

        return $name;
    }

    private static function isName($t, ...$names)
    {
        return 'name' === $t['k'] && in_array($t['name'], $names, true);
    }

    private static function isObjectName($t)
    {
        return self::isName($t, 'StripeObject', '\Stripe\StripeObject');
    }

    /** Description HTML of a property as `///` lines. */
    private static function doc($html, $indent)
    {
        if ('' === $html) {
            return '';
        }
        $s = preg_replace('#</p>\s*<p>#i', "\n\n", $html);
        $s = preg_replace('#<br\s*/?>#i', "\n", $s);
        $s = preg_replace('#<code>(.*?)</code>#is', '`$1`', $s);
        $s = preg_replace('#<a\s+href="([^"]*)"[^>]*>(.*?)</a>#is', '[$2]($1)', $s);
        $s = preg_replace('#<li>#i', "\n- ", $s);
        $s = html_entity_decode(strip_tags($s), ENT_QUOTES | ENT_HTML5);
        $out = '';
        foreach (explode("\n", trim($s)) as $line) {
            $line = trim(str_replace(["\t", '```'], [' ', "'''"], $line));
            $out .= $indent . rtrim('/// ' . $line) . "\n";
        }

        return $out;
    }

    // ------------------------------------------------------------ planning

    private function plan($cls, ReflectionClass $rc)
    {
        $this->plans[$cls] = [];
        $this->defs[$cls] = '';
        $props = docProperties($rc->getDocComment());
        $byName = [];
        foreach ($props as $p) {
            $byName[$p['name']] = $p;
        }
        $this->planEnums($cls, $rc, $byName);
        foreach ($props as $p) {
            $name = $p['name'];
            $full = rustClassName($cls) . '::' . $name;
            if (null !== $p['error']) {
                $this->notes['unparsed'][] = "{$full}  (docblock type not parsed: {$p['error']}: {$p['raw']})";

                continue;
            }
            if (!preg_match('/^[a-z_][a-z0-9_]*$/', $name)) {
                $this->notes['unparsed'][] = "{$full}  (property name is not a Rust identifier)";

                continue;
            }
            if (false !== stripos($p['desc'], 'deprecated')) {
                $this->notes['deprecated'][] = $full;
            }
            $plan = $this->planType($cls, shortName($cls), $name, $name, $p['type'], $this->enums[$cls][$name]['path'] ?? null);
            $plan['doc'] = self::doc($p['desc'], '    ');
            $plan['decl'] = $cls;
            $this->plans[$cls][$name] = $plan;
        }
    }

    private function planEnums($cls, ReflectionClass $rc, array $props)
    {
        $this->enums[$cls] = [];
        $groups = [];
        foreach ($rc->getReflectionConstants() as $c) {
            $value = $c->getValue();
            $const = $c->getName();
            if (!$c->isPublic() || !is_string($value) || $c->getDeclaringClass()->getName() !== $cls || 'OBJECT_NAME' === $const || str_starts_with($const, 'PATH_')) {
                continue;
            }
            $best = null;
            foreach ($props as $pn => $p) {
                if ('object' !== $pn && str_starts_with($const, strtoupper($pn) . '_') && (null === $best || strlen($pn) > strlen($best))) {
                    $best = $pn;
                }
            }
            if (null === $best || null === $props[$best]['type'] || !self::isName($props[$best]['type'], 'string')) {
                ++$this->counts['consts_unmatched'];

                continue;
            }
            $suffix = substr($const, strlen($best) + 1);
            if (strtolower($suffix) !== preg_replace('/[^a-z0-9]+/', '_', strtolower($value))) {
                ++$this->counts['consts_unmatched'];
                $this->notes['enum'][] = rustClassName($cls) . "::{$const} = '{$value}': the name does not spell the value, not a variant of the `{$best}` enum";

                continue;
            }
            $groups[$best][] = [$const, $suffix, $value];
        }
        foreach ($props as $pn => $p) {
            if (!isset($groups[$pn])) {
                continue;
            }
            $name = $this->typeName($cls, shortName($cls) . self::camel($pn), 'Enum', 'enum of ' . rustClassName($cls) . "::{$pn}");
            $variants = [];
            $values = [];
            foreach ($groups[$pn] as [$const, $suffix, $value]) {
                if (isset($values[$value])) {
                    $this->notes['enum'][] = rustClassName($cls) . "::{$const} = '{$value}': duplicates {$values[$value]}, no variant of its own in {$name}";

                    continue;
                }
                $variant = self::camel($suffix);
                if (preg_match('/^\d/', $variant)) {
                    $variant = 'V' . $variant;
                }
                if ('Unknown' === $variant) {
                    $variant = 'UnknownValue';
                    $this->notes['enum'][] = rustClassName($cls) . "::{$const} = '{$value}': variant {$name}::UnknownValue (`Unknown` is the catch-all for unrecognised values)";
                } elseif ('Self' === $variant) {
                    $variant = 'Self_';
                }
                while (isset($variants[$variant])) {
                    $variant .= '_';
                }
                $variants[$variant] = $value;
                $values[$value] = $const;
            }
            $def = "crate::typed_enum!(\n    /// Values of the `{$pn}` field of `" . shortName($cls) . '` (the `' . shortName($cls) . '::' . strtoupper($pn) . "_*` constants).\n    {$name} {\n";
            foreach ($variants as $variant => $value) {
                $def .= "        {$variant} = " . rstr($value) . ",\n";
            }
            $def .= "    }\n);\n";
            $this->defs[$cls] .= $def;
            $this->enums[$cls][$pn] = ['path' => resourceModPath($cls) . $name];
            ++$this->counts['enums'];
        }
    }

    /** The Rust type of a class named in a docblock, or null when it is not a generated/known class. */
    private function classPath($name, $cls)
    {
        $c = resolveClass($name, $cls);

        return null === $c ? null : rustTypePath($c);
    }

    /**
     * Classifies the members of a union: [has string, class paths, shapes, anything else].
     */
    private function unionParts($type, $cls)
    {
        $string = false;
        $classes = [];
        $shapes = [];
        $other = false;
        foreach ($type['of'] as $m) {
            if (self::isName($m, 'string')) {
                $string = true;
            } elseif (self::isObjectName($m)) {
                $classes[] = 'crate::stripe_object::StripeObject';
            } elseif ('name' === $m['k'] && null !== ($p = $this->classPath($m['name'], $cls))) {
                $classes[] = $p;
            } elseif ('shape' === $m['k']) {
                $shapes[] = $m;
            } else {
                $other = true;
            }
        }

        return [$string, $classes, $shapes, $other];
    }

    /**
     * Plans the accessor of one field.
     *
     * @param string $cls class the field belongs to
     * @param string $base name prefix for view types below this field
     * @param string $key field name
     * @param string $path dotted path from the class, for messages
     * @param array $type parsed docblock type
     * @param null|string $enum enum type path for a string field
     *
     * @return array ['ret' => Rust return type, 'call' => helper function, 'sweep' => code template]
     */
    private function planType($cls, $base, $key, $path, $type, $enum = null)
    {
        $object = 'crate::stripe_object::StripeObject';
        $full = rustClassName($cls) . '::' . $path;
        $plain = static fn ($ret, $call, $sweep = 'let _ = {a};') => ['ret' => $ret, 'call' => $call, 'sweep' => $sweep];
        $untyped = function ($list) use ($full, $plain) {
            $this->notes['untyped'][] = $full;

            return $list ? $plain('&[crate::value::Value]', 'crate::typed::value_list', 'let _ = {a}.len();') : $plain('Option<&crate::value::Value>', 'crate::typed::value');
        };
        $expandableSweep = 'if let Some(e) = {a} { let _ = (e.id(), e.object().is_some(), e.is_expanded()); }';

        switch ($type['k']) {
            case 'name':
                switch ($type['name']) {
                    case 'string':
                        return null !== $enum ? $plain("Option<{$enum}>", 'crate::typed::enumeration', 'if let Some(e) = {a} { let _ = (e.as_str(), e.to_string()); }') : $plain('Option<&str>', 'crate::typed::str');

                    case 'int':
                        return $plain('Option<i64>', 'crate::typed::int');

                    case 'float':
                        return $plain('Option<f64>', 'crate::typed::float');

                    case 'bool':
                        return $plain('Option<bool>', 'crate::typed::bool');
                }
                if (self::isObjectName($type)) {
                    return 'metadata' === $key
                        ? $plain('crate::typed::Metadata<\'_>', 'crate::typed::metadata', 'let m = {a}; let _ = (m.len(), m.is_empty(), m.get("k")); for (k, v) in m { let _ = (k, v); }')
                        : $plain("Option<&{$object}>", 'crate::typed::object');
                }
                $p = $this->classPath($type['name'], $cls);

                if (null === $p) {
                    // A class that is not generated (`\Stripe\RelatedObject`): an object at run time.
                    $this->unknownClasses[$type['name']] = ($this->unknownClasses[$type['name']] ?? 0) + 1;
                    $p = $object;
                }

                return $plain("Option<&{$p}>", 'crate::typed::object');

            case 'generic':
                $outer = $this->classPath($type['name'], $cls);
                if (null === $outer || 1 !== count($type['args']) || !preg_match('/(Collection|SearchResult)$/', $outer)) {
                    return $untyped(false);
                }
                $arg = $type['args'][0];
                $inner = 'name' === $arg['k'] && !self::isObjectName($arg) ? $this->classPath($arg['name'], $cls) : null;

                return $plain("Option<&{$outer}<" . ($inner ?? $object) . '>>', 'crate::typed::object', 'if let Some(c) = {a} { let _ = c.data().len(); }');

            case 'shape':
                $view = $this->view($cls, $base, $key, $path, $type);
                if (null === $view) {
                    return $plain("Option<&{$object}>", 'crate::typed::object');
                }

                return $plain("Option<&{$view[0]}>", 'crate::typed::object', "if let Some(v) = {a} { {$view[1]}(v, seen); }");

            case 'union':
                [$string, $classes, $shapes, $other] = $this->unionParts($type, $cls);
                if ($other || ($shapes && ($classes || count($shapes) > 1))) {
                    return $untyped(false);
                }
                if ($shapes) {
                    $view = $this->view($cls, $base, $key, $path, $shapes[0]);
                    $t = null === $view ? $object : $view[0];
                    if (!$string) {
                        return $untyped(false);
                    }

                    return $plain("Option<crate::expandable::Expandable<'_, {$t}>>", 'crate::typed::expandable', null === $view ? $expandableSweep : "if let Some(e) = {a} { let _ = e.id(); if let Some(v) = e.object() { {$view[1]}(v, seen); } }");
                }
                $t = 1 === count($classes) ? $classes[0] : $object;
                if ($string) {
                    return $plain("Option<crate::expandable::Expandable<'_, {$t}>>", 'crate::typed::expandable', $expandableSweep);
                }

                return $plain("Option<&{$object}>", 'crate::typed::object');

            case 'list':
                $of = $type['of'];
                $len = 'let _ = {a}.len();';

                switch ($of['k']) {
                    case 'name':
                        $scalar = ['string' => ['Vec<&str>', 'crate::typed::str_list'], 'int' => ['Vec<i64>', 'crate::typed::int_list'], 'float' => ['Vec<f64>', 'crate::typed::float_list'], 'bool' => ['Vec<bool>', 'crate::typed::bool_list']][$of['name']] ?? null;
                        if (null !== $scalar) {
                            return $plain($scalar[0], $scalar[1], $len);
                        }
                        $p = self::isObjectName($of) ? $object : $this->classPath($of['name'], $cls);

                        return null !== $p ? $plain("Vec<&{$p}>", 'crate::typed::object_list', $len) : $untyped(true);

                    case 'shape':
                        $view = $this->view($cls, $base, $key, $path . '[]', $of);
                        if (null === $view) {
                            return $plain("Vec<&{$object}>", 'crate::typed::object_list', $len);
                        }

                        return $plain("Vec<&{$view[0]}>", 'crate::typed::object_list', "for v in {a} { {$view[1]}(v, seen); }");

                    case 'union':
                        [$string, $classes, $shapes, $other] = $this->unionParts($of, $cls);
                        if ($other || $shapes || !$classes) {
                            return $untyped(true);
                        }
                        $t = 1 === count($classes) ? $classes[0] : $object;

                        return $string
                            ? $plain("Vec<crate::expandable::Expandable<'_, {$t}>>", 'crate::typed::expandable_list', 'for e in {a} { let _ = (e.id(), e.is_expanded()); }')
                            : $plain("Vec<&{$object}>", 'crate::typed::object_list', $len);
                }

                return $untyped(true);
        }

        return $untyped(false);
    }

    /**
     * Declares the view type of an inline object shape. Returns [type path,
     * sweep function], or null when `$cls` gets no view types.
     */
    private function view($cls, $base, $key, $path, array $shape)
    {
        if (null !== $this->viewClasses && !in_array($cls, $this->viewClasses, true)) {
            return null;
        }
        $name = $this->typeName($cls, $base . self::camel($key), 'View', 'view of ' . rustClassName($cls) . '::' . $path);
        $typePath = resourceModPath($cls) . $name;
        $sweep = 'sweep_' . str_replace('::', '_', self::modOf($cls)) . '__' . snake($name);
        $taken = $this->common;
        $names = [];
        foreach (array_keys($shape['fields']) as $fn) {
            $names[$fn] = true;
        }
        $items = '';
        $body = '';
        $fields = [];
        $count = 0;
        // The definition is assembled after the fields: nested views are
        // declared (depth first) before the view that refers to them.
        $nested = '';
        $saved = $this->defs[$cls];
        $this->defs[$cls] = '';
        foreach ($shape['fields'] as $fn => $f) {
            $fpath = $path . '.' . $fn;
            if (!preg_match('/^[a-z_][a-z0-9_]*$/', $fn)) {
                $this->notes['unparsed'][] = rustClassName($cls) . "::{$fpath}  (field name is not a Rust identifier)";

                continue;
            }
            $plan = $this->planType($cls, $name, $fn, $fpath, $f['type']);
            $fields[] = $fn;
            $acc = $this->accessorName($fn, $plan, $taken, $names, rustClassName($cls) . '::' . $fpath);
            if (null === $acc) {
                continue;
            }
            $items .= "    #[inline]\n    pub fn {$acc}(&self) -> {$plan['ret']} {\n        {$plan['call']}(&self.0, " . rstr($fn) . ")\n    }\n";
            $body .= '    ' . str_replace('{a}', "o.{$acc}()", $plan['sweep']) . "\n";
            ++$count;
        }
        $nested = $this->defs[$cls];
        $this->defs[$cls] = $saved . $nested;
        $this->defs[$cls] .= "crate::typed_view!(\n    /// The `{$path}` object of `" . shortName($cls) . "`.\n    {$name}\n);\n";
        if ('' !== $items) {
            $this->defs[$cls] .= "impl {$name} {\n{$items}}\n";
        }
        $this->counts['nested'] += $count;
        ++$this->counts['views'];
        $this->addSweep($sweep, $typePath, rustClassName($cls) . '::' . $path, null, $fields, $count, $body);

        return [$typePath, $sweep];
    }

    /**
     * The accessor name of a property, or null when it gets no accessor
     * (a string `id`: `StripeObject::id()` is that accessor).
     */
    private function accessorName($prop, array $plan, array $taken, array $propNames, $full)
    {
        if ('id' === $prop && 'Option<&str>' === $plan['ret']) {
            ++$this->counts['id'];

            return null;
        }
        if (in_array($prop, RUST_KEYWORDS, true)) {
            return $prop . '_';
        }
        if (!isset($taken[$prop])) {
            return $prop;
        }
        $name = $prop . '_field';
        while (isset($taken[$name]) || isset($propNames[$name])) {
            $name .= '_field';
        }
        $this->notes['renamed'][] = "{$full} -> {$name}()";

        return $name;
    }

    private function addSweep($fn, $typePath, $label, $classStatic, array $fields, $count, $body)
    {
        $type = str_replace('crate::', 'stripe::', $typePath);
        $this->sweepFns .= "fn {$fn}(o: &{$type}, seen: &mut Seen) {\n    let _ = o;\n    seen.insert(" . rstr($label) . ");\n{$body}}\n";
        $class = null === $classStatic ? 'None' : 'Some(&' . str_replace('crate::', 'stripe::', $classStatic) . ')';
        $this->sweepEntries[] = '    Entry { name: ' . rstr($label) . ", class: {$class}, fields: &[" . implode(', ', array_map('rstr', $fields)) . "], accessors: {$count}, run: |o, seen| {$fn}(stripe::typed::View::view(o), seen) },\n";
    }

    // ------------------------------------------------------------ emission

    /**
     * The typed part of one class: enum and view definitions plus the
     * `impl` block with the accessors.
     *
     * @param string[] $methods Rust names of the other inherent methods of the class
     */
    public function emit($cls, ReflectionClass $rc, array $methods)
    {
        // Own properties override inherited ones in place; parents first.
        $chain = [];
        for ($c = $rc; $c && isset($this->resources[$c->getName()]); $c = $c->getParentClass()) {
            array_unshift($chain, $c->getName());
        }
        $plans = [];
        foreach ($chain as $c) {
            foreach ($this->plans[$c] as $name => $plan) {
                $plans[$name] = $plan;
            }
        }
        $out = $this->defs[$cls];
        if (!$plans) {
            $this->notes['noprops'][] = rustClassName($cls);

            return $out;
        }
        $taken = $this->common + array_fill_keys($methods, true);
        if ($rc->isSubclassOf('Stripe\ApiResource')) {
            $taken += array_fill_keys($this->apiMethods, true);
        }
        $names = array_fill_keys(array_keys($plans), true);
        $short = shortName($cls);
        $items = '';
        $body = '';
        $count = 0;
        foreach ($plans as $name => $plan) {
            $acc = $this->accessorName($name, $plan, $taken, $names, rustClassName($cls) . '::' . $name);
            if (null === $acc) {
                continue;
            }
            if ($plan['decl'] !== $cls) {
                ++$this->counts['inherited'];
            }
            $items .= $plan['doc'] . "    #[inline]\n    pub fn {$acc}(&self) -> {$plan['ret']} {\n        {$plan['call']}(&self.0, " . rstr($name) . ")\n    }\n";
            $body .= '    ' . str_replace('{a}', "o.{$acc}()", $plan['sweep']) . "\n";
            ++$count;
        }
        if ('' !== $items) {
            $out .= "/// Typed, read-only access to the fields of the object.\nimpl {$short} {\n{$items}}\n";
        }
        ++$this->counts['classes'];
        $this->counts['top'] += $count;
        $mod = self::modOf($cls);
        $this->addSweep('sweep_' . str_replace('::', '_', $mod) . '__' . snake($short), rustTypePath($cls), rustClassName($cls), rustStaticPath($cls), array_keys($plans), $count, $body);

        return $out;
    }

    /** Content of `accessor_sweep.rs`. */
    public function sweepFile()
    {
        $out = HEADER . "\n// Calls every generated typed accessor. Not part of the crate: this file is\n// `include!`d by tests/typed_accessors_sweep_test.rs, which defines `Seen`\n// and `Entry`.\n\n";
        $out .= $this->sweepFns;
        $out .= "\n/// One entry per class and per view type.\npub static ENTRIES: &[Entry] = &[\n" . implode('', $this->sweepEntries) . "];\n";

        return $out;
    }

    /** The typed-accessor sections of MANIFEST.txt. */
    public function manifest()
    {
        $c = $this->counts;
        $man = "\n[typed accessors]\n";
        $man .= "  classes with accessors: {$c['classes']}\n";
        $man .= '  accessors: ' . ($c['top'] + $c['nested']) . " ({$c['top']} on classes, of which {$c['inherited']} inherited from a parent class; {$c['nested']} on nested view types)\n";
        $man .= "  enums: {$c['enums']}\n";
        $man .= "  nested view types: {$c['views']}" . (null === $this->viewClasses ? '' : ' (only for: ' . implode(', ', array_map('rustClassName', $this->viewClasses)) . ')') . "\n";
        $man .= "  string `id` properties without an accessor of their own (StripeObject::id() is the accessor): {$c['id']}\n";
        $man .= "  string constants that are not a variant of an enum (no string property spelled by their prefix): {$c['consts_unmatched']}\n";
        $sections = [
            'renamed' => 'typed accessors renamed: the property name is an existing method of the type',
            'enum' => 'typed accessors: enum notes',
            'deprecated' => 'typed accessors: properties documented as deprecated (accessor generated all the same)',
            'untyped' => 'typed accessors: no usable type in the docblock (accessor returns the raw Value)',
            'unparsed' => 'typed accessors: properties WITHOUT an accessor (docblock not understood)',
            'noprops' => 'typed accessors: classes without any documented property',
        ];
        ksort($this->unknownClasses, SORT_STRING);
        $man .= "\n[typed accessors: properties of a class that is not generated (accessor returns Option<&StripeObject>)]\n";
        foreach ($this->unknownClasses as $name => $n) {
            $man .= "  {$name}: {$n} properties\n";
        }
        foreach ($sections as $key => $title) {
            $man .= "\n[{$title}: " . count($this->notes[$key]) . "]\n";
            foreach ($this->notes[$key] as $l) {
                $man .= "  {$l}\n";
            }
        }

        return $man;
    }
}
