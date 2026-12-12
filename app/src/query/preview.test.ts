import { describe, expect, it } from 'vitest';
import { queryToEnglish, queryToTex } from './preview';

describe('queryToTex', () => {
  it('renders an explicit ATE', () => {
    expect(queryToTex('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}')).toBe(
      '\\Pr\\{ Y(X = 1) = 1 \\} - \\Pr\\{ Y(X = 0) = 1 \\}',
    );
  });

  it('renders shorthands, nesting, coefficients and joint events', () => {
    expect(queryToTex('ATE(X -> Y)')).toContain('\\mathrm{ATE}(X \\to Y)');
    expect(queryToTex('NDE(X -> Y via M)')).toContain('\\mathrm{NDE}(X \\to Y, via M)');
    expect(queryToTex('CDE(X -> Y | M = 0)')).toContain('\\mathrm{CDE}(X \\to Y \\mid M = 0)');
    expect(queryToTex('2*p{Y(X = 1) = 1}')).toContain('2 \\cdot');
    expect(queryToTex('p{X(Z = 1) = 1; X(Z = 0) = 0}')).toContain(';');
    expect(queryToTex('p{Y(M(X = 0), X = 1) = 1}')).toContain('Y(M(X = 0), X = 1) = 1');
    expect(queryToTex('-p{Y(X = 0) = 1}')).toBe('-\\Pr\\{ Y(X = 0) = 1 \\}');
  });

  it('renders shorthand options, which change the estimand', () => {
    expect(queryToTex('ATE(X -> Y; treat = 1, control = 0)')).toContain(
      '\\mathrm{ATE}(X \\to Y; treat = 1, control = 0)',
    );
    expect(queryToTex('ATE(X -> Y; level = 0)')).toContain('; level = 0');
    expect(queryToTex('NDE(X -> Y via M; ref = 1)')).toContain('; ref = 1');
    expect(queryToTex('CDE(X -> Y | M = 0; level = 0)')).toContain(
      '\\mathrm{CDE}(X \\to Y \\mid M = 0; level = 0)',
    );
  });

  it('returns null for non-queries', () => {
    expect(queryToTex('X(Z = 1) >= X(Z = 0)')).toBeNull();
    expect(queryToTex('p{Y(X = ) = 1}')).toBeNull();
    expect(queryToTex('')).toBeNull();
  });
});

describe('queryToEnglish', () => {
  it('reads an explicit ATE', () => {
    const english = queryToEnglish('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}');
    expect(english).toContain('the probability that Y when X is set to 1 equals 1');
    expect(english).toContain('minus');
  });

  it('names the shorthands', () => {
    expect(queryToEnglish('ATE(X -> Y)')).toContain('average treatment effect');
    expect(queryToEnglish('NDE(X -> Y via M)')).toContain('natural direct effect');
    expect(queryToEnglish('PNS(X -> Y)')).toContain('probability of necessity and sufficiency');
    expect(queryToEnglish('p{X(Z = 1) = 1; X(Z = 0) = 0}')).toContain('and');
  });

  it('reads shorthand options and names the exposure first', () => {
    expect(queryToEnglish('ATE(X -> Y; level = 0)')).toContain('level set to 0');
    expect(queryToEnglish('ATE(X -> Y; treat = 1, control = 0)')).toContain(
      'treat set to 1 and control set to 0',
    );
    expect(queryToEnglish('ATE(X -> Y)')).toContain('of X on Y');
  });

  it('returns null for non-queries', () => {
    expect(queryToEnglish('not a query')).toBeNull();
  });
});
