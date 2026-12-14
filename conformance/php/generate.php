<?php

// Runs every case in ../cases through akaunting/laravel-money 6.1.0 and writes
// ../fixtures/<group>.json with provenance.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use Akaunting\Money\Casts\CurrencyCast;
use Akaunting\Money\Casts\MoneyCast;
use Akaunting\Money\Currency;
use Akaunting\Money\Money;
use Akaunting\Money\Rules\CurrencyRule;
use Illuminate\Config\Repository as ConfigRepository;
use Illuminate\Container\Container;
use Illuminate\Translation\ArrayLoader;
use Illuminate\Translation\Translator;
use Illuminate\Validation\Factory as ValidatorFactory;

// Minimal Laravel container bootstrap for helpers (`config`, `trans`) and validator rules.
$container = new Container();
Container::setInstance($container);

$configPath = __DIR__ . '/vendor/akaunting/laravel-money/config/money.php';
/** @var array<string, mixed> $moneyConfig */
$moneyConfig = require $configPath;
$configRepo = new ConfigRepository(['money' => $moneyConfig]);
$container->instance('config', $configRepo);

$translator = new Translator(new ArrayLoader(), 'en');
$container->instance('translator', $translator);

$validatorFactory = new ValidatorFactory($translator, $container);
$validatorFactory->extend('currency_code', function (mixed $attribute, mixed $value, mixed $parameters, mixed $validator) use ($configRepo): bool {
    if (! is_string($value)) {
        return false;
    }

    $currencies = (array) $configRepo->get('money.currencies', []);

    return array_key_exists($value, $currencies);
});
$validatorFactory->replacer('currency_code', function (mixed $message, mixed $attribute, mixed $rule, mixed $parameters) use ($translator): string {
    return (string) $translator->get('validation.custom.invalid_currency', ['attribute' => $attribute]);
});

if (! function_exists('config')) {
    function config(?string $key = null, mixed $default = null): mixed
    {
        /** @var ConfigRepository $repo */
        $repo = Container::getInstance()->make('config');
        if ($key === null) {
            return $repo;
        }
        return $repo->get($key, $default);
    }
}

if (! function_exists('trans')) {
    /** @param array<string, mixed> $replace */
    function trans(?string $key = null, array $replace = [], ?string $locale = null): mixed
    {
        /** @var Translator $t */
        $t = Container::getInstance()->make('translator');
        if ($key === null) {
            return $t;
        }
        return $t->get($key, $replace, $locale);
    }
}

$defaultCurrencies = Currency::getCurrencies();

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true, flags: JSON_THROW_ON_ERROR);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

$files = glob($casesDir . '/*.json') ?: [];
sort($files);

foreach ($files as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        Currency::setCurrencies($defaultCurrencies);
        Money::setLocale(null);
        $out[] = [
            'id' => $case['id'],
            'in' => $case,
            'out' => dispatch($case, $moneyConfig, $validatorFactory),
        ];
    }
    $fixture = [
        'schema' => 1,
        'generated_by' => [
            'generator' => 'conformance/php/generate.php',
            'php' => PHP_VERSION,
            'icu' => INTL_ICU_VERSION,
            'packages' => $versions,
        ],
        'group' => $group,
        'cases' => $out,
    ];
    file_put_contents(
        "$outDir/$group.json",
        json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n"
    );
}

/**
 * @param array<string, mixed> $case
 * @param array<string, mixed> $moneyConfig
 * @return array<string, mixed>
 */
function dispatch(array $case, array $moneyConfig, ValidatorFactory $validatorFactory): array
{
    try {
        return ['ok' => true, 'value' => runCase($case, $moneyConfig, $validatorFactory)];
    } catch (Throwable $e) {
        return [
            'ok' => false,
            'exception' => get_class($e),
            'message' => $e->getMessage(),
        ];
    }
}

/**
 * @param array<string, mixed> $case
 * @param array<string, mixed> $moneyConfig
 */
function runCase(array $case, array $moneyConfig, ValidatorFactory $validatorFactory): mixed
{
    return match ($case['fn']) {
        'config.default_currency' => $moneyConfig['defaults']['currency'],
        'config.default_convert' => $moneyConfig['defaults']['convert'],
        'config.currencies_count' => count($moneyConfig['currencies']),
        'config.currency' => $moneyConfig['currencies'][$case['code']],

        'currency.inspect' => inspectCurrency(new Currency($case['code'])),
        'currency.static_factory' => inspectCurrency(Currency::{$case['code']}()),
        'currency.equals' => (new Currency($case['a']))->equals(new Currency($case['b'])),
        'currency.render' => [
            'render' => (new Currency($case['code']))->render(),
            'to_string' => (string) new Currency($case['code']),
        ],
        'currency.to_array' => (new Currency($case['code']))->toArray(),
        'currency.to_json' => (new Currency($case['code']))->toJson(),
        'currency.custom_registry' => (function () use ($case): array {
            Currency::setCurrencies([
                $case['code'] => [
                    'name' => 'Custom Currency',
                    'code' => 999,
                    'precision' => 2,
                    'subunit' => 100,
                    'symbol' => 'A',
                    'symbol_first' => true,
                    'decimal_mark' => '.',
                    'thousands_separator' => ',',
                ],
            ]);
            $custom = inspectCurrency(new Currency($case['code']));
            $missingRejected = false;
            try {
                new Currency($case['lookup_missing']);
            } catch (OutOfBoundsException) {
                $missingRejected = true;
            }
            return [
                'keys' => array_keys(Currency::getCurrencies()),
                'custom' => $custom,
                'missing_rejected' => $missingRejected,
            ];
        })(),

        'money.construct' => inspectMoney(new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false))),
        'money.from_money' => inspectMoney(new Money(new Money($case['amount'], new Currency($case['currency'])), new Currency($case['currency']), (bool) ($case['convert'] ?? false))),
        'money.from_closure' => inspectMoney(new Money(fn () => $case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false))),
        'money.static_factory' => inspectMoney(Money::{$case['currency']}($case['amount'], (bool) ($case['convert'] ?? false))),
        'money.static_factory_missing' => inspectMoney(Money::{$case['currency']}()),
        'money.locale' => (function () use ($case): string {
            Money::setLocale($case['set']);
            return Money::getLocale();
        })(),
        'money.same_currency' => (new Money(100, new Currency($case['a'])))->isSameCurrency(new Money(100, new Currency($case['b']))),
        'money.to_array' => json_decode(json_encode((new Money($case['amount'], new Currency($case['currency'])))->toArray()), true),
        'money.to_json' => (new Money($case['amount'], new Currency($case['currency'])))->toJson(),

        'money.compare' => (function () use ($case): array {
            $a = new Money($case['a'], new Currency($case['currency_a']));
            $b = new Money($case['b'], new Currency($case['currency_b']));
            return [
                'compare' => $a->compare($b),
                'equals' => $a->equals($b),
                'greater_than' => $a->greaterThan($b),
                'greater_than_or_equal' => $a->greaterThanOrEqual($b),
                'less_than' => $a->lessThan($b),
                'less_than_or_equal' => $a->lessThanOrEqual($b),
            ];
        })(),
        'money.predicates' => (function () use ($case): array {
            $m = new Money($case['amount'], new Currency($case['currency']));
            return [
                'is_zero' => $m->isZero(),
                'is_positive' => $m->isPositive(),
                'is_negative' => $m->isNegative(),
            ];
        })(),
        'money.add' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency_a'])))
                ->add(new Money($case['b'], new Currency($case['currency_b'])))
        ),
        'money.add_scalar' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency'])))
                ->add($case['b'], (int) ($case['mode'] ?? Money::ROUND_HALF_UP))
        ),
        'money.subtract' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency_a'])))
                ->subtract(new Money($case['b'], new Currency($case['currency_b'])))
        ),
        'money.subtract_scalar' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency'])))
                ->subtract($case['b'], (int) ($case['mode'] ?? Money::ROUND_HALF_UP))
        ),
        'money.multiply' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency'])))
                ->multiply($case['factor'], (int) ($case['mode'] ?? Money::ROUND_HALF_UP))
        ),
        'money.divide' => inspectMoney(
            (new Money($case['a'], new Currency($case['currency'])))
                ->divide($case['divisor'], (int) ($case['mode'] ?? Money::ROUND_HALF_UP))
        ),
        'money.convert' => inspectMoney(
            (new Money($case['a'], new Currency($case['from'])))
                ->convert(new Currency($case['to']), $case['ratio'], (int) ($case['mode'] ?? Money::ROUND_HALF_UP))
        ),
        'money.round' => (new Money(0, new Currency($case['currency'])))
            ->round($case['value'], (int) $case['mode']),
        'money.allocate' => array_map(
            fn (Money $part): array => inspectMoney($part),
            (new Money($case['amount'], new Currency($case['currency'])))->allocate($case['ratios'])
        ),

        'money.format' => (new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false)))->format(),
        'money.format_simple' => (new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false)))->formatSimple(),
        'money.format_without_zeroes' => (new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false)))->formatWithoutZeroes(),
        'money.format_for_humans' => (new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false)))->formatForHumans($case['locale'] ?? null),
        'money.format_locale' => (function () use ($case): string {
            $m = new Money($case['amount'], new Currency($case['currency']), (bool) ($case['convert'] ?? false));
            $callback = null;
            if (array_key_exists('max_fraction_digits', $case)) {
                $digits = (int) $case['max_fraction_digits'];
                $callback = static function (\NumberFormatter $formatter) use ($digits): void {
                    $formatter->setAttribute(\NumberFormatter::MAX_FRACTION_DIGITS, $digits);
                };
            }
            return $m->formatLocale($case['locale'] ?? null, $callback);
        })(),

        'cast.money_get' => inspectMoney((new MoneyCast())->get(null, 'money', $case['value'], [])),
        'cast.money_set' => (new MoneyCast())->set(null, 'money', new Money($case['amount'], new Currency($case['currency'])), []),
        'cast.money_set_invalid' => (new MoneyCast())->set(null, 'money', $case['value'], []),
        'cast.currency_get' => inspectCurrency((new CurrencyCast())->get(null, 'currency', $case['value'], [])),
        'cast.currency_set' => (new CurrencyCast())->set(null, 'currency', new Currency($case['currency']), []),
        'cast.currency_set_invalid' => (new CurrencyCast())->set(null, 'currency', $case['value'], []),

        'rule.currency_rule' => [
            'passes' => (new CurrencyRule())->passes('currency', $case['value']),
            'message' => (new CurrencyRule())->message(),
        ],
        'rule.currency_code' => [
            'passes' => $validatorFactory->make(['currency' => $case['value']], ['currency' => 'currency_code'])->passes(),
        ],

        'helper.money' => inspectMoney(money($case['amount'], $case['currency'], $case['convert'])),
        'helper.currency' => inspectCurrency(currency($case['currency'])),

        default => throw new InvalidArgumentException("unknown fn {$case['fn']}"),
    };
}

/** @return array<string, mixed> */
function inspectCurrency(Currency $c): array
{
    return [
        'currency' => $c->getCurrency(),
        'name' => $c->getName(),
        'code' => $c->getCode(),
        'rate' => $c->getRate(),
        'precision' => $c->getPrecision(),
        'subunit' => $c->getSubunit(),
        'symbol' => $c->getSymbol(),
        'symbol_first' => $c->isSymbolFirst(),
        'decimal_mark' => $c->getDecimalMark(),
        'thousands_separator' => $c->getThousandsSeparator(),
        'prefix' => $c->getPrefix(),
        'suffix' => $c->getSuffix(),
        'render' => $c->render(),
    ];
}

/** @return array<string, mixed> */
function inspectMoney(Money $m): array
{
    return [
        'amount' => $m->getAmount(),
        'rounded_amount' => $m->getRoundedAmount(),
        'value' => $m->getValue(),
        'currency' => $m->getCurrency()->getCurrency(),
        'formatted' => $m->format(),
        'render' => $m->render(),
    ];
}
