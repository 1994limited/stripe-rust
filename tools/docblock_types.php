<?php

/**
 * Parser for the `@property` lines of stripe-php class docblocks.
 *
 * Used by the resources section of tools/generate.php to generate typed field
 * accessors. This file only declares functions; it has no side effects.
 *
 * The docblock type grammar stripe-php uses:
 *
 *   type   := inter ('|' inter)*
 *   inter  := post ('&' post)*
 *   post   := atom ('[]')*
 *   atom   := '(' type ')'
 *           | 'object{' field (',' field)* '}'          field := name '?'? ':' type
 *           | 'array{' ... '}'
 *           | name ('<' type (',' type)* '>')?           scalars and class names
 *
 * Parsed types are plain arrays:
 *
 *   ['k' => 'name', 'name' => 'string']
 *   ['k' => 'generic', 'name' => 'Collection', 'args' => [type, ...]]
 *   ['k' => 'shape', 'fields' => [name => ['type' => type, 'optional' => bool]]]
 *   ['k' => 'list', 'of' => type]
 *   ['k' => 'union', 'of' => [type, ...]]        ('null' members are removed;
 *                                                 see 'nullable')
 *
 * Intersections `(object{...}&StripeObject)` collapse to the shape.
 */
class DocTypeError extends Exception {}

class DocTypeParser
{
    private $s;
    private $i = 0;
    private $n;

    public function __construct($s)
    {
        $this->s = $s;
        $this->n = strlen($s);
    }

    /**
     * Parses a type at the start of `$s`. Returns [type, rest of the string].
     */
    public static function parsePrefix($s)
    {
        $p = new self($s);
        $t = $p->union();

        return [$t, substr($s, $p->i)];
    }

    private function ws()
    {
        while ($this->i < $this->n && ' ' === $this->s[$this->i]) {
            ++$this->i;
        }
    }

    private function peek()
    {
        return $this->i < $this->n ? $this->s[$this->i] : '';
    }

    private function fail($what)
    {
        throw new DocTypeError("{$what} at offset {$this->i}");
    }

    private function union()
    {
        $members = [$this->inter()];
        while ('|' === $this->peek()) {
            ++$this->i;
            $members[] = $this->inter();
        }
        $nullable = false;
        $out = [];
        foreach ($members as $m) {
            if ('name' === $m['k'] && 'null' === $m['name']) {
                $nullable = true;

                continue;
            }
            if ('union' === $m['k']) {
                $nullable = $nullable || !empty($m['nullable']);
                foreach ($m['of'] as $x) {
                    $out[] = $x;
                }

                continue;
            }
            $out[] = $m;
        }
        if (!$out) {
            return ['k' => 'name', 'name' => 'null'];
        }
        if (1 === count($out)) {
            $t = $out[0];
            if ($nullable) {
                $t['nullable'] = true;
            }

            return $t;
        }

        return ['k' => 'union', 'of' => $out, 'nullable' => $nullable];
    }

    private function inter()
    {
        $members = [$this->post()];
        while ('&' === $this->peek()) {
            ++$this->i;
            $members[] = $this->post();
        }
        if (1 === count($members)) {
            return $members[0];
        }
        // `object{...}&StripeObject`: keep the shape, require the rest to be StripeObject.
        $shape = null;
        foreach ($members as $m) {
            if ('shape' === $m['k']) {
                if (null !== $shape) {
                    $this->fail('intersection of two shapes');
                }
                $shape = $m;
            } elseif ('name' !== $m['k'] || !in_array($m['name'], ['StripeObject', '\Stripe\StripeObject'], true)) {
                $this->fail('unsupported intersection');
            }
        }
        if (null === $shape) {
            $this->fail('intersection without a shape');
        }

        return $shape;
    }

    private function post()
    {
        $t = $this->atom();
        while ('[]' === substr($this->s, $this->i, 2)) {
            $this->i += 2;
            $t = ['k' => 'list', 'of' => $t];
        }

        return $t;
    }

    private function atom()
    {
        if ('(' === $this->peek()) {
            ++$this->i;
            $this->ws();
            $t = $this->union();
            $this->ws();
            if (')' !== $this->peek()) {
                $this->fail('expected )');
            }
            ++$this->i;

            return $t;
        }
        if (!preg_match('/\G[\\\\\w]+/', $this->s, $m, 0, $this->i)) {
            $this->fail('expected a type name');
        }
        $name = $m[0];
        $this->i += strlen($name);
        if ('{' === $this->peek()) {
            if ('object' !== $name && 'array' !== $name) {
                $this->fail("unexpected shape on {$name}");
            }
            ++$this->i;
            $fields = [];
            while (true) {
                $this->ws();
                if ('}' === $this->peek()) {
                    ++$this->i;

                    break;
                }
                if (!preg_match('/\G([\w-]+|\'[^\']*\'|"[^"]*")(\??):/', $this->s, $fm, 0, $this->i)) {
                    $this->fail('expected a field name');
                }
                $this->i += strlen($fm[0]);
                $this->ws();
                $ft = $this->union();
                $fields[trim($fm[1], '\'"')] = ['type' => $ft, 'optional' => '?' === $fm[2]];
                $this->ws();
                if (',' === $this->peek()) {
                    ++$this->i;
                }
            }

            return ['k' => 'shape', 'fields' => $fields, 'array' => 'array' === $name];
        }
        if ('<' === $this->peek()) {
            ++$this->i;
            $args = [];
            while (true) {
                $this->ws();
                $args[] = $this->union();
                $this->ws();
                if (',' === $this->peek()) {
                    ++$this->i;

                    continue;
                }
                if ('>' === $this->peek()) {
                    ++$this->i;

                    break;
                }
                $this->fail('expected , or >');
            }

            return ['k' => 'generic', 'name' => $name, 'args' => $args];
        }

        return ['k' => 'name', 'name' => $name];
    }
}

/**
 * The `@property` lines of a class docblock, in declaration order.
 *
 * Returns a list of ['name', 'type' (parsed, or null), 'raw' (type source),
 * 'desc' (description HTML), 'error' (parse error or null)].
 */
function docProperties($doc)
{
    $out = [];
    if (!$doc) {
        return $out;
    }
    foreach (preg_split('/\R/', $doc) as $line) {
        if (!preg_match('/^\s*\*\s*@property(-read|-write)?\s+(.*)$/', $line, $m)) {
            continue;
        }
        $rest = $m[2];

        try {
            [$type, $tail] = DocTypeParser::parsePrefix($rest);
            if (!preg_match('/^\s+\$(\w+)\s*(.*)$/', $tail, $tm)) {
                throw new DocTypeError('no property name after the type');
            }
            $out[] = ['name' => $tm[1], 'type' => $type, 'raw' => substr($rest, 0, strlen($rest) - strlen($tail)), 'desc' => trim($tm[2]), 'error' => null];
        } catch (DocTypeError $e) {
            // Recover the name so that the manifest can say which property it was.
            $name = preg_match('/\s\$(\w+)(\s|$)/', $rest, $nm) ? $nm[1] : '?';
            $out[] = ['name' => $name, 'type' => null, 'raw' => $rest, 'desc' => '', 'error' => $e->getMessage()];
        }
    }

    return $out;
}
