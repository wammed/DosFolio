// [Step 0.2 spike] Input latency statistics helper.

export interface LatencyStats {
  count: number;
  avg: number;
  p95: number;
  max: number;
}

export function computeStats(samples: number[]): LatencyStats {
  const count = samples.length;
  if (count === 0) {
    return { count: 0, avg: 0, p95: 0, max: 0 };
  }
  let sum = 0;
  let max = 0;
  for (const s of samples) {
    sum += s;
    if (s > max) max = s;
  }
  const sorted = [...samples].sort((a, b) => a - b);
  const p95Index = Math.min(count - 1, Math.ceil(count * 0.95) - 1);
  return {
    count,
    avg: sum / count,
    p95: sorted[p95Index],
    max,
  };
}

export function formatStats(stats: LatencyStats): string {
  if (stats.count === 0) return "n=0";
  return `n=${stats.count} avg=${stats.avg.toFixed(1)}ms p95=${stats.p95.toFixed(1)}ms max=${stats.max.toFixed(1)}ms`;
}
