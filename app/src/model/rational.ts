// Exact rational arithmetic on bigint, enough for evaluating affine bound terms.

export interface Q {
  num: bigint;
  den: bigint; // > 0, gcd(num, den) = 1
}

function gcd(a: bigint, b: bigint): bigint {
  a = a < 0n ? -a : a;
  b = b < 0n ? -b : b;
  while (b) [a, b] = [b, a % b];
  return a;
}

export function q(num: bigint, den: bigint = 1n): Q {
  if (den === 0n) throw new RangeError('zero denominator');
  if (den < 0n) {
    num = -num;
    den = -den;
  }
  const g = gcd(num, den) || 1n;
  return { num: num / g, den: den / g };
}

export const ZERO: Q = { num: 0n, den: 1n };

export const add = (a: Q, b: Q): Q => q(a.num * b.den + b.num * a.den, a.den * b.den);
export const mul = (a: Q, b: Q): Q => q(a.num * b.num, a.den * b.den);
export const div = (a: Q, b: Q): Q => q(a.num * b.den, a.den * b.num);
export const cmp = (a: Q, b: Q): number => {
  const l = a.num * b.den;
  const r = b.num * a.den;
  return l < r ? -1 : l > r ? 1 : 0;
};

/** Parses "3", "-1/3", "0.25", "1e-3" (strings), or a finite JS number. */
export function parseQ(x: string | number): Q {
  const s = typeof x === 'number' ? numberToDecimal(x) : x.trim();
  const frac = /^([+-]?\d+)\s*\/\s*(\d+)$/.exec(s);
  if (frac) return q(BigInt(frac[1] as string), BigInt(frac[2] as string));
  const dec = /^([+-]?)(\d*)(?:\.(\d+))?(?:[eE]([+-]?\d+))?$/.exec(s);
  if (!dec || (dec[2] === '' && dec[3] === undefined)) throw new SyntaxError(`not a number: ${s}`);
  const sign = dec[1] === '-' ? -1n : 1n;
  const intPart = dec[2] || '0';
  const fracPart = dec[3] ?? '';
  let num = BigInt(intPart + fracPart);
  let den = 10n ** BigInt(fracPart.length);
  const exp = dec[4] ? parseInt(dec[4], 10) : 0;
  if (exp >= 0) num *= 10n ** BigInt(exp);
  else den *= 10n ** BigInt(-exp);
  return q(sign * num, den);
}

function numberToDecimal(n: number): string {
  if (!Number.isFinite(n)) throw new RangeError('not a finite number');
  return String(n);
}

/** Canonical schema form: "p/q" with q >= 2, or an integer. */
export function formatQ(a: Q): string {
  return a.den === 1n ? a.num.toString() : `${a.num}/${a.den}`;
}

export function toNumber(a: Q): number {
  // Scale to keep precision for big numerators.
  const scale = 10n ** 18n;
  return Number((a.num * scale) / a.den) / 1e18;
}
