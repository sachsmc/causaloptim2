// CSV ingestion for "use my data": header row = variable names (columns are
// variables), following rows are levels. An optional trailing `count` column
// (or `n` / `weight`) makes the table a counts table: it is sent through the
// engine's `counts` input as `{counts: {variables, rows}}` (spec/api.md
// `evaluate`), not through the individual-level `rows` input, which expects
// one entry per variable per row. Without a count column every row counts
// once and the table goes through `rows`. Values must be integers (levels).

export interface CsvData {
  variables: string[];
  /** True when a trailing count/n/weight column was present. */
  counts: boolean;
  /** Rows as parsed: variable levels, plus the count when `counts` is true. */
  rows: number[][];
}

const COUNT_HEADERS = new Set(['count', 'n', 'weight']);

function parseLine(line: string): string[] {
  // Minimal CSV: quoted fields with embedded commas are supported.
  const out: string[] = [];
  let cur = '';
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i] as string;
    if (quoted) {
      if (ch === '"') {
        if (line[i + 1] === '"') {
          cur += '"';
          i++;
        } else quoted = false;
      } else cur += ch;
    } else if (ch === '"') quoted = true;
    else if (ch === ',') {
      out.push(cur);
      cur = '';
    } else cur += ch;
  }
  out.push(cur);
  return out.map((f) => f.trim());
}

export function parseCsv(text: string): CsvData {
  const lines = text.split(/\r?\n/).filter((l) => l.trim() !== '');
  if (lines.length < 2) throw new Error('CSV needs a header row and at least one data row');
  const header = parseLine(lines[0] as string);
  const hasCount = COUNT_HEADERS.has((header[header.length - 1] ?? '').toLowerCase());
  const variables = hasCount ? header.slice(0, -1) : header;
  if (variables.length === 0) throw new Error('CSV has no variable columns');
  if (variables.some((v) => !/^[A-Za-z][A-Za-z0-9]*$/.test(v))) {
    throw new Error(`CSV header must be variable names, got: ${header.join(', ')}`);
  }
  const rows: number[][] = [];
  for (const [i, line] of lines.slice(1).entries()) {
    const fields = parseLine(line);
    if (fields.length !== header.length) {
      throw new Error(`CSV row ${i + 2} has ${fields.length} fields, expected ${header.length}`);
    }
    const values = fields.map((f) => {
      if (!/^-?\d+$/.test(f)) throw new Error(`CSV row ${i + 2}: '${f}' is not an integer level`);
      return parseInt(f, 10);
    });
    rows.push(values);
  }
  return { variables, counts: hasCount, rows };
}

/** mulberry32: small deterministic PRNG, so bootstrap reruns are reproducible. */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Resample rows with replacement (bootstrap).
 *
 * Plain rows: draw one row per input row, as before. Count data: the bootstrap
 * resamples *individuals*, not aggregated cells — draw N = total count
 * individuals, each cell weighted by its count, then re-aggregate the draws
 * into count rows. Resampling aggregated rows would give every distinct cell
 * equal weight regardless of how many individuals it represents.
 */
export function resampleRows(data: CsvData, rng: () => number): CsvData {
  if (!data.counts) {
    const rows: number[][] = [];
    for (let i = 0; i < data.rows.length; i++) {
      const idx = Math.floor(rng() * data.rows.length);
      rows.push([...(data.rows[idx] as number[])]);
    }
    return { variables: data.variables, counts: false, rows };
  }
  const n = data.variables.length;
  const cells = data.rows.map((r) => r.slice(0, n));
  const total = data.rows.reduce((s, r) => s + (r[n] as number), 0);
  const drawn = new Map<string, { cell: number[]; count: number }>();
  for (let i = 0; i < total; i++) {
    const u = rng() * total;
    let acc = 0;
    let idx = cells.length - 1;
    for (let j = 0; j < data.rows.length; j++) {
      acc += data.rows[j]?.[n] ?? 0;
      if (u < acc) {
        idx = j;
        break;
      }
    }
    const key = (cells[idx] as number[]).join(',');
    const entry = drawn.get(key) ?? { cell: cells[idx] as number[], count: 0 };
    entry.count += 1;
    drawn.set(key, entry);
  }
  const rows = [...drawn.values()].map((e) => [...e.cell, e.count]);
  return { variables: data.variables, counts: true, rows };
}

export function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return NaN;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.floor(p * sorted.length)));
  return sorted[idx] as number;
}
